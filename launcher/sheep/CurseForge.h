// SPDX-License-Identifier: GPL-3.0-only
#pragma once

#include <QHash>
#include <QJsonObject>
#include <QNetworkAccessManager>
#include <QNetworkReply>
#include <QObject>
#include <QPointer>
#include <QTemporaryDir>
#include <QUrl>
#include <functional>
#include <memory>

#include "Result.h"

namespace Sheep {

// The provider is only contacted by explicit backend requests. No credentials
// or caller-supplied download URLs cross the frontend protocol.
class CurseForge final : public QObject {
   public:
    using Reply = std::function<void(QJsonObject, QString)>;
    using Key = std::function<QString()>;

    using Install = std::function<void(const QJsonObject&, const QString&, Reply)>;
    CurseForge(QNetworkAccessManager* network, Key key, Install install);
    void request(const QString& method, const QJsonObject& params, const Reply& reply);
    void downloadDependency(const QJsonObject& reference, const QString& operation, const Reply& reply);

   private:
    void fetch(const QUrl& url, const QString& operation, std::function<void(QJsonObject, QString)> receive);
    void transfer(const QJsonObject& params,
                  const QString& operation,
                  const QUrl& url,
                  const QJsonObject& info,
                  bool install,
                  Reply reply,
                  int redirects = 0);

    QNetworkAccessManager* m_network;
    Key m_key;
    Install m_install;
    QHash<QString, QPointer<QNetworkReply>> m_active;
    QHash<QString, std::shared_ptr<QTemporaryDir>> m_downloads;
};

namespace CurseForgeApi {
Result<QUrl> endpoint(const QString& method, const QJsonObject& params);
Result<QJsonObject> parse(const QString& method, const QJsonObject& params, const QJsonObject& response);
bool validDownload(const QUrl& url);
}  // namespace CurseForgeApi
}  // namespace Sheep
