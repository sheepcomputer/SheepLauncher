// SPDX-License-Identifier: GPL-3.0-only
#include <QCryptographicHash>
#include <QFile>
#include <QJsonArray>
#include <QJsonDocument>
#include <QNetworkAccessManager>
#include <QNetworkReply>
#include <QTest>
#include <QTimer>
#include <QUrlQuery>
#include <cstring>

#include "sheep/CurseForge.h"

namespace {
using Sheep::CurseForgeApi::endpoint;
using Sheep::CurseForgeApi::parse;

QJsonObject selection()
{
    return { { "section", "mods" }, { "projectId", "42" }, { "versionId", "7" } };
}

QJsonObject project()
{
    return { { "name", "Example" }, { "id", 42 }, { "gameId", 432 }, { "classId", 6 } };
}

QByteArray payload()
{
    return "sample";
}

QJsonObject file()
{
    return {
        { "id", 7 },
        { "modId", 42 },
        { "gameId", 432 },
        { "fileName", "example.jar" },
        { "fileLength", payload().size() },
        { "releaseType", 1 },
        { "downloadUrl", "https://edge.forgecdn.net/files/7/example.jar" },
        {
            "hashes",
            QJsonArray{
                QJsonObject{
                    { "algo", 1 },
                    { "value", QString::fromLatin1(QCryptographicHash::hash(payload(), QCryptographicHash::Sha1).toHex()) },
                },
            },
        },
        {
            "dependencies",
            QJsonArray{
                QJsonObject{ { "modId", 8 }, { "relationType", 3 } },
            },
        },
    };
}

class Response final : public QNetworkReply {
   public:
    Response(const QNetworkRequest& request, QByteArray data, QObject* parent) : QNetworkReply(parent), m_data(std::move(data))
    {
        setRequest(request);
        setUrl(request.url());
        setAttribute(QNetworkRequest::HttpStatusCodeAttribute, 200);
        open(ReadOnly | Unbuffered);
        QTimer::singleShot(0, this, [this] {
            if (!isFinished()) {
                emit readyRead();
                setFinished(true);
                emit finished();
            }
        });
    }
    void abort() override
    {
        setError(OperationCanceledError, "cancelled");
        setFinished(true);
        emit finished();
    }
    qint64 bytesAvailable() const override { return m_data.size() + QNetworkReply::bytesAvailable(); }

   protected:
    qint64 readData(char* data, qint64 size) override
    {
        const auto count = std::min<qint64>(size, m_data.size());
        if (count == 0) {
            return -1;
        }
        std::memcpy(data, m_data.constData(), count);
        m_data.remove(0, count);
        return count;
    }

   private:
    QByteArray m_data;
};

class Network final : public QNetworkAccessManager {
   public:
    QList<QNetworkRequest> requests;
    QByteArray bytes = payload();
    QJsonObject details = file();

   protected:
    QNetworkReply* createRequest(Operation /*operation*/, const QNetworkRequest& request, QIODevice* /*device*/) override
    {
        requests.append(request);
        const auto url = request.url();
        const auto data = url.host() == "api.curseforge.com"
                              ? QJsonDocument(QJsonObject{ { "data", url.path().endsWith("/files/7") ? details : project() } }).toJson()
                              : bytes;
        return new Response(request, data, this);
    }
};

class CurseForgeTest : public QObject {
    Q_OBJECT
   private slots:
    static void search()
    {
        const auto url = endpoint("search", { { "section", "mods" }, { "query", "a&b + c" }, { "loader", "fabric" }, { "offset", 50 } });
        QVERIFY(url);
        QCOMPARE(url->host(), "api.curseforge.com");
        const QUrlQuery query(*url);
        QCOMPARE(query.queryItemValue("classId"), "6");
        QCOMPARE(query.queryItemValue("modLoaderType"), "4");
        QCOMPARE(query.queryItemValue("searchFilter", QUrl::FullyDecoded), "a&b + c");
        QVERIFY(!endpoint("file", { { "projectId", "../1" }, { "versionId", "7" } }));
        QVERIFY(!endpoint("search", { { "offset", -1 } }));
        QVERIFY(!endpoint("search", { { "loader", "unknown" } }));
        const auto result =
            parse("search", selection(), { { "data", QJsonArray{ project() } }, { "pagination", QJsonObject{ { "totalCount", 3 } } } });
        QVERIFY(result);
        QCOMPARE(result->value("next").toInt(), 1);
    }

    static void fileValidation()
    {
        auto data = file();
        auto result = parse("file", selection(), { { "data", data } });
        QVERIFY(result);
        QCOMPARE(result->value("file").toObject().value("requiredDependencies").toInt(), 1);
        data.insert("modId", 43);
        QVERIFY(!parse("file", selection(), { { "data", data } }));
        data = file();
        data.insert("fileName", "../other.jar");
        QVERIFY(!parse("file", selection(), { { "data", data } }));
        QVERIFY(!Sheep::CurseForgeApi::validDownload(QUrl("https://edge.forgecdn.net.example.org/a.jar")));
        QVERIFY(!Sheep::CurseForgeApi::validDownload(QUrl("http://edge.forgecdn.net/a.jar")));
    }

    static void noKey()
    {
        Network network;
        Sheep::CurseForge provider(&network, [] { return QString{}; }, {});
        provider.request("capabilities", {}, [](const QJsonObject& result, const QString& error) {
            QVERIFY(error.isEmpty());
            QVERIFY(!result.value("available").toBool());
        });
        provider.request("search", {}, [](const QJsonObject&, const QString& error) { QVERIFY(!error.isEmpty()); });
        QVERIFY(network.requests.isEmpty());
    }

    static void installAndCancel()
    {
        Network network;
        bool installed = false;
        Sheep::CurseForge provider(
            &network, [] { return "fixture"; },
            [&](const QJsonObject&, const QString& path, const Sheep::CurseForge::Reply& done) {
                QFile file(path);
                installed = file.open(QIODevice::ReadOnly) && file.readAll() == payload();
                done({}, {});
            });
        auto params = selection();
        params.insert("instanceId", "demo");
        params.insert("operationId", "example");
        QJsonObject result;
        QString error;
        const auto receive = [&](const QJsonObject& value, const QString& failure) {
            result = value;
            error = failure;
        };
        provider.request("install", params, receive);
        QTRY_COMPARE(result.value("status").toString(), "installed");
        QVERIFY(installed);
        installed = false;
        result = {};
        provider.request("install", params, receive);
        bool cancelled = false;
        provider.request("cancel", params,
                         [&](const QJsonObject& value, const QString&) { cancelled = value.value("cancelled").toBool(); });
        QVERIFY(cancelled);
        QTRY_VERIFY(!error.isEmpty());
        QVERIFY(!installed);
        QVERIFY(result.isEmpty());
        params.insert("section", "modpacks");
        const auto count = network.requests.size();
        provider.request("install", params, receive);
        QCOMPARE(network.requests.size(), count);
        QVERIFY(!error.isEmpty());
    }

    static void dependencies()
    {
        Network network;
        Sheep::CurseForge provider(&network, [] { return "fixture"; }, {});
        QJsonObject result;
        QString error;
        const auto receive = [&](const QJsonObject& value, const QString& failure) {
            result = value;
            error = failure;
        };
        const QJsonObject reference{ { "projectID", 42 }, { "fileID", 7 }, { "required", true } };
        provider.downloadDependency(reference, "dependency", receive);
        QTRY_COMPARE(result.value("section").toString(), "mods");
        QVERIFY(QFile::exists(result.value("path").toString()));
        provider.request("release", { { "operationId", "dependency" } }, receive);
        result = {};
        network.details.insert("downloadUrl", QJsonValue::Null);
        provider.downloadDependency(reference, "dependency", receive);
        QTRY_VERIFY(!error.isEmpty());
        QVERIFY(result.isEmpty());
        QCOMPARE(network.requests.size(), 5);
    }

    static void download()
    {
        Network network;
        Sheep::CurseForge provider(&network, [] { return "fixture"; }, {});
        QJsonObject result;
        QString error;
        const auto receive = [&](const QJsonObject& value, const QString& failure) {
            result = value;
            error = failure;
        };
        provider.request("download", selection(), receive);
        QTRY_VERIFY(!result.isEmpty() || !error.isEmpty());
        QVERIFY2(error.isEmpty(), qPrintable(error));
        QCOMPARE(network.requests.size(), 3);
        QVERIFY(network.requests[0].hasRawHeader("x-api-key"));
        QVERIFY(network.requests[1].hasRawHeader("x-api-key"));
        QVERIFY(!network.requests[2].hasRawHeader("x-api-key"));
        const auto path = result.value("path").toString();
        QFile output(path);
        QVERIFY(output.open(QIODevice::ReadOnly));
        QCOMPARE(output.readAll(), payload());
        output.close();
        provider.request("release", { { "operationId", result.value("operationId") } }, receive);
        QVERIFY(!QFile::exists(path));
        result = {};
        network.bytes = "broken";
        provider.request("download", selection(), receive);
        QTRY_VERIFY(!error.isEmpty());
        QVERIFY(result.isEmpty());
        network.details.insert("downloadUrl", QJsonValue::Null);
        network.requests.clear();
        provider.request("download", selection(), receive);
        QTRY_COMPARE(result.value("status").toString(), "blocked");
        QCOMPARE(network.requests.size(), 2);
    }
};

}  // namespace

extern int main(int argc, char** argv);
QTEST_GUILESS_MAIN(CurseForgeTest)
#include "CurseForge_test.moc"
