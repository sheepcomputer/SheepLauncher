#pragma once

#include <optional>

#include <QImage>
#include <QList>
#include <QObject>
#include <QSet>
#include <QTimer>

#include "minecraft/auth/AccountData.h"
#include "minecraft/auth/AuthStep.h"
#include "tasks/Task.h"

class AuthFlow : public Task {
    Q_OBJECT

   public:
    enum class Action { Refresh, Login, DeviceCode };

    explicit AuthFlow(AccountData* data, Action action = Action::Refresh);
    virtual ~AuthFlow() = default;

    void executeTask() override;
    void markShared() { m_shared = true; }
    bool isShared() const { return m_shared; }
    AccountState previousState() const { return m_previousState; }
    bool timedOut() const { return m_timedOut; }

    AccountTaskState taskState() { return m_taskState; }

   public slots:
    bool abort() override;

   signals:
    void authorizeWithBrowser(const QUrl& url);
    void authorizeWithBrowserWithExtra(QString url, QString code, int expiresIn);

   protected:
    AuthFlow(AccountData* data, std::chrono::milliseconds timeout);
    AccountData* stepData() { return m_data; }
    void succeed();
    void nextStep();
    QList<AuthStep::Ptr> m_steps;

   private slots:
    // NOTE: true -> non-terminal state, false -> terminal state
    bool changeState(AccountTaskState newState, QString reason = QString());
    void stepFinished(AccountTaskState resultingState, QString message);

   private:
    void stopStep();
    AccountState m_previousState;
    QTimer m_deadline;
    bool m_shared = false;
    bool m_timedOut = false;
    AccountTaskState m_taskState = AccountTaskState::STATE_CREATED;
    AuthStep::Ptr m_currentStep;
    std::optional<AccountData> m_stagedRefresh;
    AccountData* m_data = nullptr;
    AccountData* m_account = nullptr;
};
