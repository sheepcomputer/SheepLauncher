// SPDX-License-Identifier: GPL-3.0-only
#include "CurseForge.h"

#include <QCoreApplication>
#include <QCryptographicHash>
#include <QFile>
#include <QJsonArray>
#include <QJsonDocument>
#include <QNetworkAccessManager>
#include <QNetworkReply>
#include <QNetworkRequest>
#include <QRegularExpression>
#include <QTemporaryDir>
#include <QTextDocumentFragment>
#include <QUrlQuery>
#include <QUuid>
#include <algorithm>
#include <memory>
#include <utility>

#include "BuildConfig.h"

namespace Sheep {
namespace {
constexpr int g_minecraft = 432;
constexpr int g_pageSize = 50;
constexpr qint64 g_maxResponse = 8LL * 1024 * 1024;
constexpr qint64 g_maxFile = 256LL * 1024 * 1024;
constexpr qsizetype g_maxTransfers = 8;

QString tr(const char* text)
{
    return QCoreApplication::translate("CurseForge", text);
}

const QHash<QString, int>& classes()
{
    static const QHash<QString, int> s_values{
        { "mods", 6 }, { "resourcepacks", 12 }, { "shaderpacks", 6552 }, { "datapacks", 6945 }, { "modpacks", 4471 },
    };
    return s_values;
}

const QHash<QString, int>& loaders()
{
    static const QHash<QString, int> s_values{ { "forge", 1 }, { "fabric", 4 }, { "quilt", 5 }, { "neoforge", 6 } };
    return s_values;
}

const QHash<QString, int>& sorts()
{
    static const QHash<QString, int> s_values{
        { "featured", 1 }, { "popularity", 2 }, { "updated", 3 }, { "name", 4 }, { "author", 5 }, { "downloads", 6 },
    };
    return s_values;
}

int id(const QJsonValue& value)
{
    if (value.isDouble()) {
        return std::max(0, value.toInt());
    }
    const auto text = value.toString();
    const int number = text.toInt();
    return number > 0 && text == QString::number(number) ? number : 0;
}

QString section(const QJsonObject& params)
{
    return params.value("section").toString("modpacks");
}

QString webLink(const QJsonValue& value)
{
    const QUrl url(value.toString(), QUrl::StrictMode);
    return url.isValid() && url.scheme() == "https" && !url.host().isEmpty() && url.userInfo().isEmpty() ? url.toString() : QString{};
}

Result<QJsonObject> project(const QJsonObject& value, int classId, int expected)
{
    const int number = id(value.value("id"));
    const auto name = value.value("name").toString();
    if (number == 0 || (expected != 0 && number != expected) || value.value("gameId").toInt() != g_minecraft ||
        value.value("classId").toInt() != classId || name.isEmpty() || !value.value("isAvailable").toBool(true)) {
        return std::unexpected(tr("CurseForge returned an unexpected project."));
    }
    const auto links = value.value("links").toObject();
    const auto authors = value.value("authors").toArray();
    return QJsonObject{
        { "id", QString::number(number) },
        { "name", name.left(128) },
        { "description", value.value("summary").toString().left(1024) },
        { "author", authors.isEmpty() ? QString{} : authors.first().toObject().value("name").toString().left(128) },
        { "logoUrl", webLink(value.value("logo").toObject().value("thumbnailUrl")) },
        { "homepage", webLink(links.value("websiteUrl")) },
        { "source", webLink(links.value("sourceUrl")) },
        { "issues", webLink(links.value("issuesUrl")) },
        { "wiki", webLink(links.value("wikiUrl")) },
        { "downloads", value.value("downloadCount").toInteger() },
    };
}

Result<QJsonObject> file(const QJsonObject& value, const QJsonObject& params)
{
    const int number = id(value.value("id"));
    const int expected = id(params.value("versionId"));
    const auto name = value.value("fileName").toString();
    const auto gameVersions = value.value("gameVersions").toArray();
    const auto release = value.value("releaseType").toInt();
    const auto length = value.value("fileLength").toInteger();
    const auto extension = name.section('.', -1).toLower();
    const bool allowed = extension == "zip" || (section(params) == "mods" && extension == "jar");
    if (number == 0 || id(params.value("projectId")) == 0 || (expected != 0 && number != expected) ||
        id(value.value("modId")) != id(params.value("projectId")) || value.value("gameId").toInt() != g_minecraft || release < 1 ||
        release > 3 || length <= 0 || !allowed || name.startsWith('.') || name.toUtf8().size() > 255 || name.contains('/') ||
        name.contains('\\') || name.contains(':') ||
        std::ranges::any_of(name, [](QChar c) { return c.category() == QChar::Other_Control; })) {
        return std::unexpected(tr("CurseForge returned an invalid or mismatched file."));
    }
    QString hash;
    for (const auto& item : value.value("hashes").toArray()) {
        const auto entry = item.toObject();
        if (entry.value("algo").toInt() == 1) {
            hash = entry.value("value").toString().toLower();
        }
    }
    static const QRegularExpression s_sha1(QStringLiteral(R"(\A[0-9a-f]{40}\z)"));
    const auto url = QUrl(value.value("downloadUrl").toString(), QUrl::StrictMode);
    const bool blocked = url.isEmpty() || !value.value("isAvailable").toBool(true);
    const bool downloadable = !blocked && length <= g_maxFile && CurseForgeApi::validDownload(url) && s_sha1.match(hash).hasMatch();
    QJsonArray dependencies;
    int required = 0;
    int optional = 0;
    for (const auto& item : value.value("dependencies").toArray()) {
        const auto dependency = item.toObject();
        const auto relation = dependency.value("relationType").toInt();
        const auto target = id(dependency.value("modId"));
        if (target == 0 || relation < 1 || relation > 6) {
            return std::unexpected(tr("CurseForge returned an invalid dependency."));
        }
        if (relation == 3) {
            ++required;
        }
        if (relation == 2) {
            ++optional;
        }
        dependencies.append(QJsonObject{ { "projectId", QString::number(target) }, { "relationType", relation } });
    }
    const auto* const prerelease = release == 2 ? "beta" : "alpha";
    return QJsonObject{
        { "id", QString::number(number) },
        { "projectId", QString::number(id(value.value("modId"))) },
        { "name", value.value("displayName").toString(name).left(128) },
        { "filename", name },
        { "releaseType", release == 1 ? "release" : prerelease },
        { "released", value.value("fileDate").toString() },
        { "gameVersions", gameVersions },
        { "size", length },
        { "sha1", hash },
        { "blocked", blocked },
        { "downloadable", downloadable },
        { "requiredDependencies", required },
        { "optionalDependencies", optional },
        { "dependencies", dependencies },
    };
}

QNetworkRequest networkRequest(const QUrl& url)
{
    QNetworkRequest request(url);
    request.setAttribute(QNetworkRequest::RedirectPolicyAttribute, QNetworkRequest::ManualRedirectPolicy);
    request.setAttribute(QNetworkRequest::CookieLoadControlAttribute, QNetworkRequest::Manual);
    request.setAttribute(QNetworkRequest::CookieSaveControlAttribute, QNetworkRequest::Manual);
    request.setAttribute(QNetworkRequest::AuthenticationReuseAttribute, QNetworkRequest::Manual);
    request.setAttribute(QNetworkRequest::CacheSaveControlAttribute, false);
    request.setAttribute(QNetworkRequest::CacheLoadControlAttribute, QNetworkRequest::AlwaysNetwork);
    request.setTransferTimeout(30000);
    return request;
}

QString failure(const QNetworkReply* response)
{
    const int status = response->attribute(QNetworkRequest::HttpStatusCodeAttribute).toInt();
    if (status == 401 || status == 403) {
        return tr("CurseForge denied access. Check the configured API key or file permissions.");
    }
    if (status == 429) {
        return tr("CurseForge rate limit reached. Try again later.");
    }
    if (status == 404) {
        return tr("The CurseForge project or file was not found.");
    }
    if (response->error() == QNetworkReply::OperationCanceledError) {
        return tr("The CurseForge request was canceled.");
    }
    if (response->error() != QNetworkReply::NoError || status != 200) {
        return tr("The CurseForge request failed.");
    }
    return {};
}
}  // namespace

namespace CurseForgeApi {
bool validDownload(const QUrl& url)
{
    return url.isValid() && url.scheme() == "https" && url.userInfo().isEmpty() && !url.hasFragment() &&
           (url.port() == -1 || url.port() == 443) &&
           (url.host() == BuildConfig.FLAME_DOWNLOAD_HOST || url.host() == "media.forgecdn.net" || url.host() == "mediafilez.forgecdn.net");
}

Result<QUrl> endpoint(const QString& method, const QJsonObject& params)
{
    const int classId = classes().value(section(params));
    const int projectId = id(params.value("projectId"));
    const int versionId = id(params.value("versionId"));
    const auto query = params.value("query").toString();
    const auto game = params.value("gameVersion").toString();
    const auto loader = params.value("loader").toString().toLower();
    const int offset = params.value("offset").toInt(0);
    const auto sort = params.value("sort").toString("popularity").toLower();
    const int category = id(params.value("categoryId"));
    if (classId == 0 || (params.contains("sort") && !params.value("sort").isString()) ||
        (params.contains("section") && !params.value("section").isString()) ||
        (params.contains("query") && !params.value("query").isString()) || query.size() > 256 ||
        (params.contains("gameVersion") && !params.value("gameVersion").isString()) || game.size() > 64 ||
        (params.contains("loader") && !params.value("loader").isString()) || (!loader.isEmpty() && !loaders().contains(loader)) ||
        (params.contains("offset") && params.value("offset").toInt(-1) < 0) || offset > 10000 - g_pageSize ||
        (params.contains("categoryId") && category == 0) || !sorts().contains(sort) || (params.contains("projectId") && projectId == 0) ||
        (params.contains("versionId") && versionId == 0)) {
        return std::unexpected(tr("Invalid CurseForge search or file selection."));
    }
    QUrl url(BuildConfig.FLAME_BASE_URL);
    QUrlQuery options;
    QString path;
    if (method == "search" || method == "categories") {
        path = method == "search" ? "/mods/search" : "/categories";
        options.addQueryItem("gameId", QString::number(g_minecraft));
        options.addQueryItem("classId", QString::number(classId));
    } else if (projectId != 0) {
        path = QString("/mods/%1").arg(projectId);
        if (method == "versions") {
            path += "/files";
        } else if (method == "file" && versionId != 0) {
            path += QString("/files/%1").arg(versionId);
        } else if (method == "description") {
            path += "/description";
        } else if (method != "project") {
            return std::unexpected(tr("Choose a CurseForge project and file."));
        }
    } else {
        return std::unexpected(tr("Choose a CurseForge project."));
    }
    if (method == "search" || method == "versions") {
        options.addQueryItem("index", QString::number(offset));
        options.addQueryItem("pageSize", QString::number(g_pageSize));
        if (!game.isEmpty()) {
            options.addQueryItem("gameVersion", QString::fromLatin1(QUrl::toPercentEncoding(game)));
        }
        if (!loader.isEmpty()) {
            options.addQueryItem("modLoaderType", QString::number(loaders().value(loader)));
        }
    }
    if (method == "search") {
        options.addQueryItem("sortField", QString::number(sorts().value(sort)));
        options.addQueryItem("sortOrder", "desc");
        if (!query.isEmpty()) {
            options.addQueryItem("searchFilter", QString::fromLatin1(QUrl::toPercentEncoding(query)));
        }
        if (category != 0) {
            options.addQueryItem("categoryId", QString::number(category));
        }
    }
    url.setPath(url.path() + path);
    url.setQuery(options);
    return url;
}

Result<QJsonObject> parse(const QString& method, const QJsonObject& params, const QJsonObject& response)
{
    const auto data = response.value("data");
    const auto classId = classes().value(section(params));
    if (method == "description") {
        if (!data.isString()) {
            return std::unexpected(tr("CurseForge returned an invalid description."));
        }
        return QJsonObject{ { "description", QTextDocumentFragment::fromHtml(data.toString()).toPlainText().left(32768) } };
    }
    if (method == "project" || method == "file") {
        const auto result =
            method == "project" ? project(data.toObject(), classId, id(params.value("projectId"))) : file(data.toObject(), params);
        if (!result) {
            return std::unexpected(result.error());
        }
        return QJsonObject{ { method, *result } };
    }
    if (!data.isArray() || data.toArray().size() > (method == "categories" ? 1000 : g_pageSize)) {
        return std::unexpected(tr("CurseForge returned an invalid catalog."));
    }
    QJsonArray items;
    for (const auto& item : data.toArray()) {
        const auto value = item.toObject();
        if (method == "categories") {
            if (value.value("classId").toInt() == classId && id(value.value("id")) != 0 && !value.value("name").toString().isEmpty()) {
                items.append(
                    QJsonObject{ { "id", QString::number(id(value.value("id"))) }, { "name", value.value("name").toString().left(128) } });
            }
            continue;
        }
        const auto result = method == "search" ? project(value, classId, 0) : file(value, params);
        if (!result) {
            return std::unexpected(result.error());
        }
        items.append(*result);
    }
    QJsonObject result{ { method == "search" ? "projects" : method, items } };
    const int next = params.value("offset").toInt() + static_cast<int>(items.size());
    if (method != "categories" && !items.isEmpty() && next <= 10000 - g_pageSize &&
        next < response.value("pagination").toObject().value("totalCount").toInt()) {
        result.insert("next", next);
    }
    return result;
}
}  // namespace CurseForgeApi

CurseForge::CurseForge(QNetworkAccessManager* network, Key key, Install install)
    : m_network(network), m_key(std::move(key)), m_install(std::move(install))
{}

void CurseForge::fetch(const QUrl& url, const QString& operation, Reply receive)
{
    auto request = networkRequest(url);
    request.setRawHeader("Accept", "application/json");
    request.setRawHeader("x-api-key", m_key().toUtf8());
    auto* response = m_network->get(request);
    m_active.insert(operation, response);
    response->setReadBufferSize(g_maxResponse + 1);
    connect(response, &QNetworkReply::readyRead, response, [response] {
        if (response->bytesAvailable() > g_maxResponse) {
            response->abort();
        }
    });
    connect(response, &QNetworkReply::finished, this, [this, response, operation, receive = std::move(receive)] {
        response->deleteLater();
        m_active.remove(operation);
        const auto error = failure(response);
        if (!error.isEmpty()) {
            receive({}, error);
            return;
        }
        const auto data = QJsonDocument::fromJson(response->readAll());
        if (!data.isObject()) {
            receive({}, tr("CurseForge returned invalid JSON."));
            return;
        }
        receive(data.object(), {});
    });
}

void CurseForge::request(const QString& method, const QJsonObject& params, const Reply& reply)
{
    const auto operation = params.value("operationId").toString(QUuid::createUuid().toString(QUuid::Id128));
    static const QRegularExpression s_validOperation(QStringLiteral(R"(\A[A-Za-z0-9_-]{1,64}\z)"));
    if (method == "capabilities") {
        reply(
            {
                { "available", !m_key().isEmpty() },
                { "provider", "curseforge" },
                { "sections", QJsonArray::fromStringList(classes().keys()) },
            },
            {});
        return;
    }
    if (!s_validOperation.match(operation).hasMatch() || (params.contains("operationId") && !params.value("operationId").isString())) {
        reply({}, tr("Invalid CurseForge operation ID."));
        return;
    }
    if ((method == "cancel" || method == "release") && !params.contains("operationId")) {
        reply({}, tr("Specify the CurseForge operation ID."));
        return;
    }
    if (method == "cancel") {
        const auto pending = m_active.value(operation);
        const bool active = !pending.isNull();
        if (pending) {
            pending->abort();
        }
        reply({ { "cancelled", active } }, {});
        return;
    }
    if (method == "release") {
        reply({ { "released", m_downloads.remove(operation) } }, {});
        return;
    }
    if (m_key().isEmpty()) {
        reply({}, tr("CurseForge requires a configured API key."));
        return;
    }
    if (m_active.contains(operation) || m_downloads.contains(operation) || m_active.size() >= g_maxTransfers ||
        (method == "download" && m_downloads.size() + m_active.size() >= g_maxTransfers)) {
        reply({}, tr("A CurseForge operation is already active or the download limit was reached."));
        return;
    }
    const bool install = method == "install";
    const bool transferFile = install || method == "download";
    const auto action = transferFile ? QString("file") : method;
    const auto url = CurseForgeApi::endpoint(action, params);
    if (!url) {
        reply({}, url.error());
        return;
    }
    if (install && section(params) == "modpacks" && params.value("trust") != true) {
        reply({}, tr("Confirm that you trust this modpack before installing it."));
        return;
    }
    if (install && section(params) != "modpacks" && params.value("instanceId").toString().isEmpty()) {
        reply({}, tr("Choose an instance and a resource section."));
        return;
    }
    auto receive = [this, action, params, operation, transferFile, install, reply](const QJsonObject& data, const QString& error) {
        if (!error.isEmpty()) {
            reply({}, error);
            return;
        }
        const auto parsed = CurseForgeApi::parse(action, params, data);
        if (!parsed) {
            reply({}, parsed.error());
            return;
        }
        if (!transferFile) {
            reply(*parsed, {});
            return;
        }
        const auto info = parsed->value("file").toObject();
        const auto game = params.value("gameVersion").toString();
        const auto versions = info.value("gameVersions").toArray();
        if (!game.isEmpty() && !versions.contains(game)) {
            reply({}, tr("This CurseForge file does not support the selected Minecraft version."));
            return;
        }
        const auto loader = params.value("loader").toString().toLower();
        if (section(params) == "mods" && !loader.isEmpty() &&
            !std::ranges::any_of(versions, [&](const QJsonValue& version) { return version.toString().toLower() == loader; })) {
            reply({}, tr("This CurseForge file does not support the selected mod loader."));
            return;
        }
        if (info.value("blocked").toBool()) {
            reply({ { "status", "blocked" }, { "file", info } }, {});
            return;
        }
        if (!info.value("downloadable").toBool()) {
            reply({}, tr("CurseForge did not supply a supported, verifiable download."));
            return;
        }
        transfer(params, operation, QUrl(data.value("data").toObject().value("downloadUrl").toString(), QUrl::StrictMode), info, install,
                 reply);
    };
    if (action == "categories" || action == "search" || action == "project") {
        fetch(*url, operation, std::move(receive));
        return;
    }
    // File records do not identify their project class. Verify it separately
    // before accepting a file for a specific installation directory.
    const auto projectUrl = CurseForgeApi::endpoint("project", params);
    if (!projectUrl) {
        reply({}, projectUrl.error());
        return;
    }
    fetch(*projectUrl, operation,
          [this, params, operation, url = *url, receive = std::move(receive)](const QJsonObject& data, const QString& error) {
              if (!error.isEmpty()) {
                  receive({}, error);
                  return;
              }
              const auto result = CurseForgeApi::parse("project", params, data);
              if (!result) {
                  receive({}, result.error());
                  return;
              }
              fetch(url, operation, std::move(receive));
          });
}

void CurseForge::downloadDependency(const QJsonObject& reference, const QString& operation, const Reply& reply)
{
    QJsonObject params{ { "projectId", reference.value("projectID") }, { "versionId", reference.value("fileID") } };
    const auto url = CurseForgeApi::endpoint("project", params);
    if (!url || m_key().isEmpty() || m_active.contains(operation) || m_downloads.contains(operation) || m_active.size() >= g_maxTransfers) {
        reply({}, tr("Could not resolve the required CurseForge file."));
        return;
    }
    fetch(*url, operation, [this, params, operation, reply](const QJsonObject& data, const QString& error) mutable {
        if (!error.isEmpty()) {
            reply({}, error);
            return;
        }
        const auto type = classes().key(data.value("data").toObject().value("classId").toInt());
        if (type.isEmpty() || type == "modpacks") {
            reply({}, tr("The modpack requires an unsupported CurseForge project type."));
            return;
        }
        params.insert("section", type);
        const auto checked = CurseForgeApi::parse("project", params, data);
        if (!checked) {
            reply({}, checked.error());
            return;
        }
        const auto fileUrl = CurseForgeApi::endpoint("file", params);
        if (!fileUrl) {
            reply({}, fileUrl.error());
            return;
        }
        fetch(*fileUrl, operation, [this, params, operation, reply](const QJsonObject& data, const QString& error) {
            if (!error.isEmpty()) {
                reply({}, error);
                return;
            }
            const auto parsed = CurseForgeApi::parse("file", params, data);
            if (!parsed) {
                reply({}, parsed.error());
                return;
            }
            const auto info = parsed->value("file").toObject();
            if (!info.value("downloadable").toBool()) {
                reply({}, tr("A required CurseForge file is blocked or unavailable. Project %1, file %2.")
                              .arg(info.value("projectId").toString(), info.value("id").toString()));
                return;
            }
            transfer(params, operation, QUrl(data.value("data").toObject().value("downloadUrl").toString(), QUrl::StrictMode), info, false,
                     reply);
        });
    });
}

void CurseForge::transfer(const QJsonObject& params,
                          const QString& operation,
                          const QUrl& url,
                          const QJsonObject& info,
                          bool install,
                          Reply reply,
                          int redirects)
{
    if (!CurseForgeApi::validDownload(url) || redirects > 3) {
        reply({}, tr("CurseForge redirected to an unsupported download address."));
        return;
    }
    const auto directory = std::make_shared<QTemporaryDir>();
    const auto path = directory->filePath(info.value("filename").toString());
    const auto output = std::make_shared<QFile>(path);
    if (!directory->isValid() || !output->open(QIODevice::WriteOnly | QIODevice::NewOnly)) {
        reply({}, tr("Could not stage the CurseForge download."));
        return;
    }
    const auto size = info.value("size").toInteger();
    const auto digest = std::make_shared<QCryptographicHash>(QCryptographicHash::Sha1);
    auto* response = m_network->get(networkRequest(url));
    m_active.insert(operation, response);
    response->setReadBufferSize(1024LL * 1024);
    const auto write = [response, output, digest, size] {
        const auto bytes = response->readAll();
        if (bytes.size() > size - output->size() || output->write(bytes) != bytes.size()) {
            return false;
        }
        digest->addData(bytes);
        return true;
    };
    connect(response, &QNetworkReply::readyRead, response, [response, write] {
        if (!write()) {
            response->abort();
        }
    });
    connect(
        response, &QNetworkReply::finished, this,
        [this, response, operation, params, info, install, directory, output, digest, size, write, redirects, reply = std::move(reply)] {
            response->deleteLater();
            m_active.remove(operation);
            const auto redirect = response->attribute(QNetworkRequest::RedirectionTargetAttribute).toUrl();
            if (!redirect.isEmpty() && response->error() == QNetworkReply::NoError) {
                output->close();
                transfer(params, operation, response->url().resolved(redirect), info, install, reply, redirects + 1);
                return;
            }
            const auto error = failure(response);
            if (!error.isEmpty()) {
                reply({}, error);
                return;
            }
            if (!write() || !output->flush() || output->size() != size ||
                digest->result().toHex() != info.value("sha1").toString().toLatin1()) {
                reply({}, tr("The CurseForge download did not match the expected size or checksum."));
                return;
            }
            output->close();
            if (!install) {
                m_downloads.insert(operation, directory);
                reply(
                    {
                        { "status", "downloaded" },
                        { "file", info },
                        { "operationId", operation },
                        { "path", output->fileName() },
                        { "section", section(params) },
                    },
                    {});
                return;
            }
            m_install(params, output->fileName(), [reply, info, directory](QJsonObject result, QString failure) {
                if (failure.isEmpty() && !result.value("cancelled").toBool()) {
                    result.insert("status", "installed");
                    result.insert("file", info);
                }
                reply(std::move(result), std::move(failure));
            });
        });
}
}  // namespace Sheep
