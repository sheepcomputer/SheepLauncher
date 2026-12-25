// SPDX-License-Identifier: GPL-3.0-only

#include "InstanceIcons.h"

#include <fcntl.h>
#include <sys/stat.h>
#include <unistd.h>
#include <QBuffer>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QHash>
#include <QImageReader>
#include <QImageWriter>
#include <QJsonArray>
#include <QSaveFile>
#include <QScopeGuard>
#include <QSet>
#include <QTemporaryDir>
#include <algorithm>

#include "Application.h"
#include "FileDescriptor.h"
#include "FileSystem.h"
#include "icons/IconList.h"
#include "icons/IconUtils.h"

namespace Sheep {
namespace {

QString tr(const char* text)
{
    return QCoreApplication::translate("InstanceIcons", text);
}

constexpr qint64 g_maxInputBytes = qint64{ 16 } * 1024 * 1024;
constexpr int g_maxImageDimension = 4096;
constexpr int g_iconSize = 512;
constexpr qsizetype g_maxImportCount = 8;

bool validKey(const QString& key)
{
    return !key.isEmpty() && key == key.trimmed() && !key.startsWith('.') && !key.contains('/') && !key.contains('\\') &&
           !key.contains(':') && QFile::encodeName(key).size() <= 240 &&
           std::ranges::none_of(key, [](QChar character) { return character.category() == QChar::Other_Control; });
}

const QHash<QString, QString>& builtInArtwork()
{
    static const auto s_artwork = [] {
        const QDir directory(":/icons/sheep/instances");
        QHash<QString, QString> result{ { "grass", directory.filePath("grass.png") } };
        // Colons are forbidden in custom icon keys, including existing uploads.
        for (const auto& file : directory.entryList({ "sheep-gradient-*.png" }, QDir::Files)) {
            const auto name = QFileInfo(file).completeBaseName().sliced(QStringLiteral("sheep-gradient-").size());
            result.insert("sheep-gradient:" + name, directory.filePath(file));
        }
        return result;
    }();
    return s_artwork;
}

bool regularIcon(const QFileInfo& file)
{
    struct stat info = {};
    return ::lstat(QFile::encodeName(file.absoluteFilePath()).constData(), &info) == 0 && S_ISREG(info.st_mode) && info.st_nlink == 1 &&
           info.st_size > 0 && info.st_size <= g_maxInputBytes;
}

QFileInfoList customFiles(const QDir& directory)
{
    const auto files = directory.entryInfoList(QDir::Files | QDir::NoSymLinks, QDir::Name | QDir::IgnoreCase);
    QHash<QString, qsizetype> counts;
    for (const auto& file : files) {
        if (IconUtils::isIconSuffix(file.suffix().toLower())) {
            ++counts[file.completeBaseName().toCaseFolded()];
        }
    }
    QFileInfoList available;
    for (const auto& file : files) {
        const auto key = file.completeBaseName();
        const auto folded = key.toCaseFolded();
        if (validKey(key) && folded != "default" && folded != "grass" && counts.value(folded) == 1 &&
            IconUtils::isIconSuffix(file.suffix()) && regularIcon(file)) {
            available.append(file);
        }
    }
    return available;
}

QFileInfo customFile(const QDir& directory, const QString& key)
{
    if (!validKey(key)) {
        return {};
    }
    for (const auto& file : customFiles(directory)) {
        if (file.completeBaseName() == key) {
            return file;
        }
    }
    return {};
}

QImage readIcon(const QFileInfo& source)
{
    const auto fd = openFile(QFile::encodeName(source.absoluteFilePath()).constData(), O_RDONLY | O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC);
    if (fd < 0) {
        return {};
    }
    QFile file;
    if (!file.open(fd, QIODevice::ReadOnly, QFileDevice::AutoCloseHandle)) {
        ::close(fd);
        return {};
    }
    struct stat info = {};
    if (::fstat(fd, &info) != 0 || !S_ISREG(info.st_mode) || info.st_size <= 0 || info.st_size > g_maxInputBytes) {
        return {};
    }
    auto bytes = file.read(g_maxInputBytes + 1);
    if (bytes.isEmpty() || bytes.size() > g_maxInputBytes || file.error() != QFileDevice::NoError) {
        return {};
    }
    QBuffer buffer(&bytes);
    buffer.open(QIODevice::ReadOnly);
    QImageReader reader(&buffer);
    const auto size = reader.size();
    if (size.isEmpty() || size.width() > g_maxImageDimension || size.height() > g_maxImageDimension) {
        return {};
    }
    if (size.width() > g_iconSize || size.height() > g_iconSize) {
        reader.setScaledSize(size.scaled(g_iconSize, g_iconSize, Qt::KeepAspectRatio));
    }
    return reader.read();
}

bool sameFile(int left, int right, const QByteArray& name)
{
    struct stat a = {};
    struct stat b = {};
    return ::fstatat(left, name.constData(), &a, AT_SYMLINK_NOFOLLOW) == 0 &&
           ::fstatat(right, name.constData(), &b, AT_SYMLINK_NOFOLLOW) == 0 && a.st_dev == b.st_dev && a.st_ino == b.st_ino;
}

QImage readIconInput(const QString& path, QString& error)
{
    const QFileInfo source(path);
    if (!source.isAbsolute() || path.contains(QChar::Null) || !validKey(source.completeBaseName()) ||
        !IconUtils::isIconSuffix(source.suffix().toLower())) {
        error = tr("Choose a supported local image with a usable filename.");
        return {};
    }
    const auto image = readIcon(source);
    if (image.isNull()) {
        error = tr("Could not read the image. Choose a supported image no larger than 4096 × 4096 pixels and 16 MiB.");
    }
    return image;
}

bool replaceIcon(const QFileInfo& target, const QString& source, QString& error)
{
    const auto image = readIconInput(source, error);
    if (image.isNull()) {
        return false;
    }
    QSaveFile output(target.absoluteFilePath());
    output.setDirectWriteFallback(false);
    const auto format = target.suffix().toLatin1();
    if (!output.open(QIODevice::WriteOnly) || !image.save(&output, format.constData()) || !output.commit()) {
        error = tr("Could not replace the custom icon. The original icon was kept.");
        return false;
    }
    return true;
}

QStringList importIcons(const QDir& directory, const QJsonValue& input, QString& error)
{
    const auto paths = input.toArray();
    if (paths.isEmpty() || paths.size() > g_maxImportCount) {
        error = tr("Choose one to eight local image files.");
        return {};
    }

    constexpr int directoryFlags = O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC;
    const auto destination = openFile(QFile::encodeName(directory.absolutePath()).constData(), directoryFlags);
    if (destination < 0) {
        error = tr("Could not open the icon directory for import.");
        return {};
    }
    const auto closeDestination = qScopeGuard([destination] { ::close(destination); });

    QSet<QString> used{ "default", "grass" };
    for (const auto& file : directory.entryInfoList(QDir::AllEntries | QDir::Hidden | QDir::System | QDir::NoDotAndDotDot)) {
        used.insert(file.completeBaseName().toCaseFolded());
    }

    const QTemporaryDir staging(directory.filePath(".sheep-icons-XXXXXX"));
    if (!staging.isValid()) {
        error = tr("Could not prepare the icon directory for import.");
        return {};
    }
    QStringList keys;
    for (const auto& value : paths) {
        const auto path = value.toString();
        const QFileInfo source(path);
        const auto key = source.completeBaseName();
        const auto image = readIconInput(path, error);
        if (image.isNull()) {
            return {};
        }
        if (used.contains(key.toCaseFolded())) {
            error = tr("An icon with this name already exists. Rename the image and retry.");
            return {};
        }
        if (!image.save(staging.filePath(key + ".png"), "PNG")) {
            error = tr("Could not write the imported icon.");
            return {};
        }
        used.insert(key.toCaseFolded());
        keys.append(key);
    }

    const auto stageDirectory = openFile(QFile::encodeName(staging.path()).constData(), directoryFlags);
    if (stageDirectory < 0) {
        error = tr("Could not open the prepared icons for import.");
        return {};
    }
    const auto closeStage = qScopeGuard([stageDirectory] { ::close(stageDirectory); });
    QList<QByteArray> installed;
    for (const auto& key : keys) {
        const auto filename = QFile::encodeName(key + ".png");
        // An exclusive hard link publishes a complete PNG without replacing an existing entry.
        if (::linkat(stageDirectory, filename.constData(), destination, filename.constData(), 0) != 0) {
            error = tr("Could not install the icons. An icon may already exist or the directory may be unwritable.");
            for (const auto& name : installed) {
                if (sameFile(stageDirectory, destination, name) && ::unlinkat(destination, name.constData(), 0) != 0) {
                    error = tr("Could not finish importing the icons or undo every file added.");
                }
            }
            return {};
        }
        installed.append(filename);
    }
    return keys;
}

QString instanceIconsDirectory()
{
    const QFileInfo root(QDir::cleanPath(APPLICATION->icons()->getDirectory()));
    return root.isDir() && !root.isSymLink() && root.canonicalFilePath() == root.absoluteFilePath() ? root.absoluteFilePath() : QString();
}

QFileInfo installedCustomIcon(const QString& key)
{
    const auto path = instanceIconsDirectory();
    return path.isEmpty() ? QFileInfo{} : customFile(QDir(path), key);
}

}  // namespace

QString currentInstanceIconKey(const QString& key)
{
    // Keep existing selections in the same slot when a bundled palette is replaced.
    static const QHash<QString, QString> s_replacements{
        { "sheep-gradient:yunagi", "sheep-gradient:benibana" },
        { "sheep-gradient:tetsusabi", "sheep-gradient:ruri" },
        { "sheep-gradient:urushi", "sheep-gradient:seiji" },
    };
    return s_replacements.value(key, key);
}

bool isBuiltInIcon(const QString& key)
{
    return builtInArtwork().contains(currentInstanceIconKey(key));
}

QJsonArray customInstanceIcons()
{
    const auto path = instanceIconsDirectory();
    if (path.isEmpty()) {
        return {};
    }
    QJsonArray entries;
    const auto writable = QImageWriter::supportedImageFormats();
    for (const auto& file : customFiles(QDir(path))) {
        entries.append(QJsonObject{ { "key", file.completeBaseName() },
                                    { "path", file.absoluteFilePath() },
                                    { "replaceable", writable.contains(file.suffix().toLatin1()) } });
    }
    return entries;
}

bool isCustomInstanceIcon(const QString& key)
{
    return installedCustomIcon(key).isFile();
}

QImage loadInstanceIcon(const QString& key)
{
    if (isBuiltInIcon(key)) {
        return QImage(builtInArtwork().value(currentInstanceIconKey(key)));
    }
    const auto file = installedCustomIcon(key);
    return file.isFile() ? readIcon(file) : QImage{};
}

QJsonObject instanceIcons(const QString& method, const QJsonObject& params, QString& error)
{
    const auto path = instanceIconsDirectory();
    if (path.isEmpty()) {
        error = tr("The configured icon directory is unavailable or uses a symbolic link.");
        return {};
    }
    const QDir directory(path);
    QStringList imported;
    auto* icons = APPLICATION->icons();
    if (method == "instances.icons.import") {
        imported = importIcons(directory, params.value("paths"), error);
        icons->directoryChanged(path);
        if (!error.isEmpty()) {
            return {};
        }
    } else if (method == "instances.icons.remove" || method == "instances.icons.replace") {
        const auto key = params.value("icon").toString();
        const auto file = customFile(directory, key);
        if (!file.isFile()) {
            error = tr("Choose an installed custom icon.");
            return {};
        }
        if (method == "instances.icons.replace") {
            const auto paths = params.value("paths").toArray();
            if (paths.size() != 1) {
                error = tr("Choose one local image to replace the custom icon.");
                return {};
            }
            if (!replaceIcon(file, paths.first().toString(), error)) {
                return {};
            }
        } else if (!FS::trash(file.absoluteFilePath())) {
            error = tr("Could not move the custom icon to the Trash.");
            return {};
        }
        icons->directoryChanged(path);
    }

    return {
        { "icons", customInstanceIcons() },
        { "firstImported", imported.isEmpty() ? QJsonValue(QJsonValue::Null) : QJsonValue(imported.first()) },
    };
}

}  // namespace Sheep
