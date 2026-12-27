// SPDX-License-Identifier: GPL-3.0-only

#pragma once

#include <QElapsedTimer>
#include <QJsonObject>
#include <QJsonValue>
#include <QObject>
#include <QPointer>
#include <QTimer>
#include <functional>
#include <memory>
#include <optional>
#include <utility>

#include "Accounts.h"
#include "LaunchController.h"
#include "Library.h"
#include "launch/LaunchTask.h"
#include "minecraft/MinecraftInstance.h"
#include "tasks/Task.h"

namespace Sheep {

class LaunchSession : public QObject {
    Q_OBJECT

   public:
    explicit LaunchSession(MinecraftInstance* instance, Accounts& accounts, QJsonObject options, QObject* parent = nullptr);

    QString start(const QString& resourceSettings, const QList<LaunchSession*>& earlier);
    QString environmentProfile() const;
    bool joinsServer() const { return m_options.value("quickPlay").toObject().value("type") == "server"; }
    bool usesPlayer(const QString& environmentId, const QString& playerId) const;
    bool cancel();
    void frontendDisconnected();
    bool respond(const QString& promptId, const QJsonValue& response);

   signals:
    void launchEvent(const QJsonObject& payload);
    void finished();

   private:
    void beginLaunch();
    void observeLaunch(LaunchTask* launch);
    void observeStep(Task* step);
    void reportStarted(qint64 pid);
    void requestConfirmation(const QString& title, const QString& message, std::function<void(bool)> reply);
    QJsonArray downloadDetails(const QList<DownloadFailure>& failures) const;
    void reportProgress();
    QString progressText(QString text) const;
    void finish(const QString& error = {});

    std::shared_ptr<InstanceLock> m_playerLock;
    std::unique_ptr<MinecraftInstance> m_player;
    QPointer<MinecraftInstance> m_instance;
    Accounts& m_accounts;
    QJsonObject m_options;
    LaunchController* m_controller = nullptr;
    QPointer<Task> m_step;
    QPointer<LaunchTask> m_launch;
    QPointer<Task> m_currentStep;
    QList<TaskStepProgress> m_subtasks;
    std::optional<std::pair<qint64, qint64>> m_stepProgress;
    QList<QPointer<LaunchSession>> m_earlierPlayers;
    QString m_readyPath;
    QElapsedTimer m_startup;
    QTimer m_progressTimer;
    QJsonObject m_lastProgress;
    bool m_processStarted = false;
    QJsonObject m_accountRecovery;
    QString m_promptId;
    std::function<void(bool)> m_promptReply;
    bool m_profiled = false;
    bool m_reportedStarted = false;
    bool m_finished = false;
};

}  // namespace Sheep
