// SPDX-License-Identifier: GPL-3.0-only
#pragma once

#include <QJsonDocument>
#include <QJsonObject>
#include <QNetworkReply>
#include <QOAuthOobReplyHandler>
#include <functional>

#include "minecraft/auth/AuthStep.h"

namespace MicrosoftAuth {
// Read the OAuth error before Qt reduces different HTTP failures to NetworkError.
// Never forward the response body or error_description to logs or the frontend.
class RefreshReply final : public QOAuthOobReplyHandler {
   public:
    using Failure = std::function<void(AccountTaskState, QNetworkReply::NetworkError)>;

    RefreshReply(QObject* parent, Failure failure) : QOAuthOobReplyHandler(parent), m_failure(std::move(failure)) {}

    static AccountTaskState classify(int status, const QString& error)
    {
        if (status == 0 || status == 408 || status == 429 || status >= 500 || error == "temporarily_unavailable" ||
            error == "server_error") {
            return AccountTaskState::STATE_OFFLINE;
        }
        if ((status == 400 || status == 401) && error == "invalid_grant") {
            return AccountTaskState::STATE_FAILED_HARD;
        }
        if ((status == 400 || status == 401) &&
            (error == "interaction_required" || error == "login_required" || error == "consent_required")) {
            return AccountTaskState::STATE_DISABLED;
        }
        return AccountTaskState::STATE_FAILED_SOFT;
    }

   protected:
    void networkReplyFinished(QNetworkReply* reply) override
    {
        const int status = reply->attribute(QNetworkRequest::HttpStatusCodeAttribute).toInt();
        const auto error = QJsonDocument::fromJson(reply->peek(65536)).object().value("error").toString();
        if (status != 200 || reply->error() != QNetworkReply::NoError || !error.isEmpty()) {
            m_failure(classify(status, error), reply->error());
            return;
        }
        QOAuthOobReplyHandler::networkReplyFinished(reply);
    }

   private:
    Failure m_failure;
};
}  // namespace MicrosoftAuth
