// SPDX-License-Identifier: GPL-3.0-only
#pragma once

#include <QCryptographicHash>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QJsonDocument>
#include <QJsonObject>
#include <QMap>
#include <QSaveFile>
#include <QSet>
#include <algorithm>
#include <cstdint>
#include <optional>

namespace ModrinthOverrides {
inline constexpr auto g_baseline = "override-hashes.json";

// The empty digest represents a missing file. Never confuse a read error with deletion.
inline std::optional<QString> digest(const QString& path)
{
    const QFileInfo info(path);
    if (!info.exists()) {
        return QString{};
    }
    QFile file(path);
    QCryptographicHash hash(QCryptographicHash::Sha256);
    if (!info.isFile() || !file.open(QIODevice::ReadOnly) || !hash.addData(&file) || file.error() != QFile::NoError) {
        return std::nullopt;
    }
    return QString::fromLatin1(hash.result().toHex());
}

inline bool save(const QDir& index, const QJsonObject& hashes)
{
    QSaveFile file(index.filePath(g_baseline));
    const auto bytes = QJsonDocument(hashes).toJson(QJsonDocument::Compact);
    return file.open(QIODevice::WriteOnly) && file.write(bytes) == bytes.size() && file.commit();
}

inline QString pathKey(const QString& path)
{
#if defined(Q_OS_MACOS) || defined(Q_OS_WIN)
    return path.normalized(QString::NormalizationForm_C).toCaseFolded();
#else
    return path;
#endif
}

inline bool validHash(const QString& hash)
{
    return hash.size() == 64 && std::ranges::all_of(hash, [](QChar c) { return (c >= '0' && c <= '9') || (c >= 'a' && c <= 'f'); });
}

enum class Action : std::uint8_t { Apply, Keep, Review };

inline Action decide(const QString& previous, const QString& local, const QString& incoming, bool legacy)
{
    if (local == incoming) {
        return Action::Apply;
    }
    if (legacy) {
        return Action::Review;
    }
    if (local == previous) {
        return Action::Apply;
    }
    if (incoming == previous) {
        return Action::Keep;
    }
    return Action::Review;
}

struct Plan {
    QMap<QString, QString> localHashes;
    QStringList keep;
    QMap<QString, QString> conflicts;
};
}  // namespace ModrinthOverrides
