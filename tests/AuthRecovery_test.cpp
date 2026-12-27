// SPDX-License-Identifier: GPL-3.0-only
#include <QOAuth2AuthorizationCodeFlow>
#include <QSignalSpy>
#include <QTest>

#include "minecraft/auth/AuthFlow.h"
#include "minecraft/auth/RefreshReply.h"

namespace {
using State = AccountTaskState;

class StalledStep final : public AuthStep {
   public:
    using AuthStep::AuthStep;
    QString describe() override { return "Stalled"; }
    void perform() override { m_data->msaToken.refresh_token = "unverified"; }
    void abort() override
    {
        stopped = true;
        emit finished(State::STATE_FAILED_HARD, {});
    }
    bool stopped = false;
};

class StalledFlow final : public AuthFlow {
   public:
    explicit StalledFlow(AccountData* data) : AuthFlow(data, std::chrono::milliseconds(20)) { m_steps.append(step); }
    shared_qobject_ptr<StalledStep> step = makeShared<StalledStep>(stepData());
};

class InvalidGrant final : public QNetworkReply {
   public:
    explicit InvalidGrant(QObject* parent) : QNetworkReply(parent)
    {
        setAttribute(QNetworkRequest::HttpStatusCodeAttribute, 400);
        setHeader(QNetworkRequest::ContentTypeHeader, "application/json");
        setError(ContentAccessDenied, "Bad request");
        open(ReadOnly);
        QTimer::singleShot(0, this, [this] {
            setFinished(true);
            emit errorOccurred(error());
            emit finished();
        });
    }
    void abort() override {}
    qint64 bytesAvailable() const override { return m_body.size() + QNetworkReply::bytesAvailable(); }

   protected:
    qint64 readData(char* data, qint64 size) override
    {
        if (m_body.isEmpty()) {
            return -1;
        }
        const auto count = std::min<qint64>(size, m_body.size());
        memcpy(data, m_body.constData(), count);
        m_body.remove(0, count);
        return count;
    }

   private:
    QByteArray m_body = R"({"error":"invalid_grant"})";
};

class FakeNetwork final : public QNetworkAccessManager {
   protected:
    QNetworkReply* createRequest(Operation /*operation*/, const QNetworkRequest& /*request*/, QIODevice* /*outgoing*/) override
    {
        return new InvalidGrant(this);
    }
};

class AuthRecoveryTest : public QObject {
    Q_OBJECT
   private slots:
    static void classification()
    {
        for (const int status : { 0, 408, 429, 503 }) {
            QCOMPARE(MicrosoftAuth::RefreshReply::classify(status, "invalid_grant"), State::STATE_OFFLINE);
        }
        QCOMPARE(MicrosoftAuth::RefreshReply::classify(400, "temporarily_unavailable"), State::STATE_OFFLINE);
        QCOMPARE(MicrosoftAuth::RefreshReply::classify(401, "interaction_required"), State::STATE_DISABLED);
        QCOMPARE(MicrosoftAuth::RefreshReply::classify(400, "invalid_client"), State::STATE_FAILED_SOFT);
        QCOMPARE(MicrosoftAuth::RefreshReply::classify(401, {}), State::STATE_FAILED_SOFT);
    }

    static void revoked()
    {
        FakeNetwork network;
        QOAuth2AuthorizationCodeFlow oauth;
        auto result = State::STATE_CREATED;
        oauth.setNetworkAccessManager(&network);
        oauth.setReplyHandler(new MicrosoftAuth::RefreshReply(&oauth, [&](State state, auto) { result = state; }));
        oauth.setAccessTokenUrl(QUrl("https://example.invalid/token"));
        oauth.setClientIdentifier("test");
        oauth.setRefreshToken("synthetic");
        oauth.refreshAccessToken();
        QTRY_COMPARE(result, State::STATE_FAILED_HARD);
    }

    static void deadline()
    {
        AccountData data;
        data.msaToken.refresh_token = "saved";
        StalledFlow flow(&data);
        QSignalSpy done(&flow, &Task::finished);
        flow.start();
        QVERIFY(done.wait(1000));
        QVERIFY(flow.timedOut());
        QVERIFY(flow.step->stopped);
        emit flow.step->finished(State::STATE_WORKING, {});
        QCOMPARE(done.count(), 1);
        QCOMPARE(data.accountState, AccountState::Offline);
        QCOMPARE(data.networkError, QNetworkReply::TimeoutError);
        QCOMPARE(data.msaToken.refresh_token, "saved");
    }

    static void cancellation()
    {
        AccountData data;
        data.msaToken.refresh_token = "saved";
        StalledFlow flow(&data);
        const QSignalSpy done(&flow, &Task::finished);
        flow.start();
        QVERIFY(flow.abort());
        QVERIFY(flow.step->stopped);
        QVERIFY(!flow.abort());
        QTest::qWait(40);
        QCOMPARE(done.count(), 1);
        QVERIFY(!flow.timedOut());
        QCOMPARE(data.msaToken.refresh_token, "saved");
    }
};
}  // namespace

extern int main(int argc, char** argv);
QTEST_GUILESS_MAIN(AuthRecoveryTest)
#include "AuthRecovery_test.moc"
