// SPDX-License-Identifier: GPL-3.0-only

#include "LaunchSession.h"

#include <QCoreApplication>
#include <QFileInfo>
#include <QJsonArray>
#include <QRegularExpression>
#include <QTimer>
#include <QUrl>
#include <QUuid>
#include <algorithm>
#include <cmath>
#include <limits>
#include <utility>

#include "Accounts.h"
#include "Application.h"
#include "InstanceSettings.h"
#include "LaunchController.h"
#include "launch/LaunchTask.h"
#include "minecraft/MinecraftInstance.h"
#include "minecraft/auth/AccountList.h"
#include "settings/SettingsObject.h"

namespace Sheep {

LaunchSession::LaunchSession(MinecraftInstance* instance, Accounts& accounts, QJsonObject options, QObject* parent)
    : QObject(parent), m_instance(instance), m_accounts(accounts), m_options(std::move(options))
{
    // Limit IPC and frontend updates when many downloads report at once.
    m_progressTimer.setSingleShot(true);
    m_progressTimer.setInterval(80);
    connect(&m_progressTimer, &QTimer::timeout, this, &LaunchSession::reportProgress);
}

QString LaunchSession::environmentProfile() const
{
    return m_options.contains("environmentId") ? m_options.value("profileId").toString().toLower() : QString{};
}

bool LaunchSession::usesPlayer(const QString& environmentId, const QString& playerId) const
{
    return m_options.value("environmentId") == environmentId && m_options.value("playerId") == playerId;
}

QString LaunchSession::start(const QString& resourceSettings, const QList<LaunchSession*>& earlier)
{
    if (m_controller || m_finished) {
        return tr("This launch request has already started.");
    }
    if (!m_instance || !m_instance->canLaunch()) {
        return tr("The requested Minecraft instance is unavailable or already running.");
    }

    const bool player = m_options.contains("environmentId") || m_options.contains("playerId");
    if (player && (environmentProfile().isEmpty() || m_options.contains("rememberAccount") || m_options.contains("chosenProfileId") ||
                   m_options.contains("accountId") || m_options.contains("demoName") || m_options.contains("offlineName") ||
                   m_options.contains("username"))) {
        return tr("Choose a saved account for this player without changing the launcher default.");
    }

    const bool allowInvalid = m_options.value("allowInvalidUsername").toBool();
    const auto validLaunchName = [allowInvalid](const QString& name) {
        if (!allowInvalid) {
            return Accounts::validOfflineName(name);
        }
        return !name.isEmpty() && !name.contains(QChar::Null) && !name.contains('\n') && !name.contains('\r');
    };
    const auto demoName = m_options.value("demoName");
    const bool demo = !demoName.isUndefined();
    if (demo) {
        if (!demoName.isString() || !validLaunchName(demoName.toString())) {
            return tr("Use 3–16 letters, numbers or underscores for the demo name.");
        }
        if (m_options.contains("offlineName") || m_options.contains("username") || m_options.contains("accountId") ||
            m_options.contains("profileId") || m_options.contains("chosenProfileId") || m_options.contains("rememberAccount")) {
            return tr("A demo launch cannot specify an account or an offline name.");
        }
        if (!m_instance->supportsDemo()) {
            return tr("This instance's Minecraft version does not support demo mode.");
        }
    }

    const auto offlineName = m_options.value("offlineName");
    if (!offlineName.isUndefined() && (!offlineName.isString() || !validLaunchName(offlineName.toString()))) {
        return tr("Use 3–16 letters, numbers or underscores for the offline name.");
    }
    if (!offlineName.isUndefined() && m_options.contains("username")) {
        return tr("Use offlineName for an offline launch.");
    }

    MinecraftAccountPtr account;
    std::optional<QString> pinnedAccount;
    const auto remember = m_options.value("rememberAccount");
    if (!demo) {
        const auto* accounts = APPLICATION->accounts();
        account = accounts ? accounts->defaultAccount() : nullptr;
        const auto activeId = account ? account->profileId().toLower() : QString();
        const auto requestedId = m_options.value("accountId");
        if (!requestedId.isUndefined() && !requestedId.isString()) {
            return tr("accountId must be a string.");
        }
        const bool shortcutAccount = m_options.contains("profileId");
        pinnedAccount = shortcutAccount ? std::optional(m_options.value("profileId").toString().toLower()) : instanceAccountId(*m_instance);
        const auto chosen = m_options.value("chosenProfileId");
        if ((!remember.isUndefined() && !remember.isBool()) || (remember.toBool() && chosen.isUndefined())) {
            return tr("Choose an account before setting the launcher default.");
        }
        if (!chosen.isUndefined()) {
            if (!chosen.isString() || chosen.toString().isEmpty()) {
                return tr("Choose a signed-in Minecraft account.");
            }
            if (pinnedAccount || account) {
                return tr("The launch account preferences have changed. Launch the instance again.");
            }
            pinnedAccount = chosen.toString().toLower();
        }
        if (pinnedAccount) {
            const auto& profileId = *pinnedAccount;
            const int index = accounts && !profileId.isEmpty() ? accounts->findAccountByProfileId(profileId, Qt::CaseInsensitive) : -1;
            account = index >= 0 ? accounts->at(index) : nullptr;
            if (!chosen.isUndefined() && !m_accounts.canChooseForLaunch(account)) {
                return tr("The chosen Minecraft account is unavailable. Choose a signed-in account and retry.");
            }
            if (!account) {
                if (player) {
                    return tr("The player's account is unavailable. Choose another saved account.");
                }
                return shortcutAccount ? tr("The shortcut account is unavailable. Sign in to that account and retry.")
                                       : tr("The account selected for this instance is unavailable. Choose a saved account in instance "
                                            "settings or use the launcher account.");
            }
        } else if (!requestedId.isUndefined() && requestedId.toString() != activeId) {
            return tr("The active Minecraft account has changed. Choose the account again and retry.");
        }
    }

    auto mode = offlineName.isUndefined() ? LaunchMode::Normal : LaunchMode::Offline;
    auto launchName = offlineName.toString();
    if (demo) {
        mode = LaunchMode::Demo;
        launchName = demoName.toString();
    } else if (account) {
        static const QRegularExpression s_profileIdPattern(QStringLiteral("\\A[0-9a-f]{32}\\z"));
        if (!s_profileIdPattern.match(account->profileId().toLower()).hasMatch() || account->profileId() == QString(32, '0')) {
            return tr("The active account has no valid Microsoft Minecraft profile. Sign in again and retry.");
        }
        if (m_options.contains("username")) {
            return tr("The active account supplies the Minecraft username.");
        }
    }

    MinecraftLaunchOptions options;
    options.headless = true;
    options.useInstanceJoinTarget = !player;

    if (m_options.contains("javaPath")) {
        options.javaPath = m_options.value("javaPath").toString();
        const QFileInfo java(options.javaPath);
        if (!java.isAbsolute() || !java.isFile() || !java.isExecutable()) {
            return tr("javaPath must point to an executable Java binary.");
        }
    }

    if (m_options.contains("agentPath")) {
        const auto agentPath = m_options.value("agentPath").toString();
        const QFileInfo agent(agentPath);
        if (!agent.isAbsolute() || !agent.isFile() || !agent.isReadable() || agentPath.contains('=') || agentPath.contains(QChar::Null)) {
            return tr("agentPath must point to a readable native agent file.");
        }
        const auto windowId = m_options.value("windowId").toInteger(-1);
        const auto frontendPid = m_options.value("frontendPid").toInteger(-1);
        const auto topInset = m_options.value("topInset").toDouble(-1);
        constexpr auto maxUInt32 = std::numeric_limits<quint32>::max();
        if (windowId <= 0 || std::cmp_greater(windowId, maxUInt32) || frontendPid <= 0 || std::cmp_greater(frontendPid, maxUInt32) ||
            topInset < 0 || !std::isfinite(topInset)) {
            return tr("A native window agent requires windowId, frontendPid, and topInset.");
        }

        options.javaArguments = {
            QStringLiteral("-Duser.language=en"),
            QStringLiteral("-Dapple.awt.UIElement=true"),
            QStringLiteral("-agentpath:%1=%2,%3,%4")
                .arg(agentPath, QString::number(windowId), QString::number(frontendPid), QString::number(topInset, 'f', 6)),
        };
    }

    if (m_options.contains("width") || m_options.contains("height")) {
        const auto width = m_options.value("width").toInt();
        const auto height = m_options.value("height").toInt();
        if (width <= 0 || height <= 0) {
            return tr("width and height must both be positive integers.");
        }
        options.windowSize = QSize(width, height);
    }

    const auto environment = m_options.value("env");
    if (!environment.isUndefined() && !environment.isObject()) {
        return tr("env must be an object containing string values.");
    }
    const auto envObject = environment.toObject();
    for (auto iter = envObject.constBegin(); iter != envObject.constEnd(); ++iter) {
        const auto key = iter.key();
        const auto value = iter.value().toString();
        if (key != "MINECRAFT_WORKSPACE_TAB_SELECTION" || !iter.value().isString() || value.contains(QChar::Null)) {
            return tr("Invalid environment variable in the launch request.");
        }
        options.environment.insert(key, value);
    }

    if (m_options.contains("agentPath")) {
        if (!resourceSettings.isEmpty()) {
            options.environment.insert("SHEEP_RESOURCE_SETTINGS", resourceSettings);
            if (player) {
                m_readyPath = resourceSettings + ".ready-" + QUuid::createUuid().toString(QUuid::Id128);
                options.environment.insert("SHEEP_PLAYER_READY", m_readyPath);
                for (auto* other : earlier) {
                    if (other->m_options.value("environmentId") == m_options.value("environmentId") && !other->m_readyPath.isEmpty()) {
                        m_earlierPlayers.append(other);
                    }
                }
            }
        }
        options.environment.insert("MINECRAFT_WORKSPACE_BACKEND_PID", QString::number(QCoreApplication::applicationPid()));
    }

    MinecraftTarget::Ptr quickPlay;
    const auto target = m_options.value("quickPlay").toObject();
    if (m_options.contains("quickPlay")) {
        const auto type = target.value("type").toString();
        const auto value = target.value("value").toString();
        if ((type != "server" && type != "world") || value.trimmed().isEmpty() || value.contains('\r') || value.contains('\n') ||
            value.contains(QChar::Null)) {
            return tr("quickPlay requires a server address or a world name.");
        }
        if (player && type == "server") {
            static const QRegularExpression s_address(QStringLiteral(R"(\A(\[[0-9a-fA-F:.]+\]|[^\s:/\\@?#%\[\]]+)(?::([0-9]{1,5}))?\z)"));
            const auto match = s_address.match(value);
            const auto port = match.captured(2);
            if (value.size() > 255 || !match.hasMatch() || (!port.isEmpty() && port.toUShort() == 0)) {
                return tr("Enter a valid multiplayer server address.");
            }
        }
        quickPlay = std::make_shared<MinecraftTarget>(MinecraftTarget::parse(value, type == "world"));
    }

    if (player) {
        QString error;
        m_player = Library::environmentPlayer(*m_instance, m_options.value("environmentId").toString(),
                                              m_options.value("playerId").toString(), m_playerLock, error);
        if (!m_player) {
            return error;
        }
        m_instance = m_player.get();
    }

    // A world belongs to the launch instance, which can be an independent player copy.
    if (target.value("type") == "world") {
        const auto value = target.value("value").toString();
        const QFileInfo saves(m_instance->gameRoot() + "/saves");
        const QFileInfo world(saves.absoluteFilePath() + "/" + value);
        const QFileInfo level(world.absoluteFilePath() + "/level.dat");
        if (value == "." || value == ".." || value.contains('/') || value.contains('\\') || saves.isSymLink() || world.isSymLink() ||
            level.isSymLink() || !level.isFile()) {
            return tr("Choose an existing world in this instance's saves folder.");
        }
    }

    auto owner = account;
    if (account && account->accountType() == AccountType::Offline) {
        owner = m_accounts.offlineOwner(true);
    }

    const auto profilerKey = m_instance->settings()->get("Profiler").toString();
    const auto profiler = profilerKey == "jprofiler" || profilerKey == "jvisualvm" ? APPLICATION->profilers().value(profilerKey) : nullptr;
    if (profiler) {
        QString error;
        if (!profiler->checkForLaunch(&error)) {
            return tr("Couldn't start %1: %2").arg(profiler->name(), error);
        }
    }

    if (remember.toBool() && pinnedAccount) {
        if (const auto error = m_accounts.select(*pinnedAccount); !error.isEmpty()) {
            return error;
        }
    }

    m_controller = new LaunchController;
    m_controller->setParent(this);
    m_controller->setInstance(m_instance);
    m_controller->setProfiler(profiler.get());
    m_profiled = profiler != nullptr;
    connect(m_controller, &LaunchController::waitingForProfiler, this, [this](const QString& name, const QString& message) {
        m_promptId = QUuid::createUuid().toString(QUuid::WithoutBraces);
        emit launchEvent({
            { "type", "profiler_wait" },
            { "promptId", m_promptId },
            { "name", name },
            { "message", message },
        });
    });
    m_controller->setHeadlessAccount(account, owner, pinnedAccount.has_value());
    m_controller->setLaunchMode(mode);
    m_controller->setOfflineName(launchName);
    m_controller->setLaunchOptions(std::move(options));
    m_controller->setTargetToJoin(std::move(quickPlay));
    connect(m_controller, &LaunchController::launchTaskCreated, this, &LaunchSession::observeLaunch);
    connect(m_controller, &Task::status, this, [this](const QString& status) {
        emit launchEvent({ { "type", "progress" }, { "message", status }, { "current", 0 }, { "total", -1 } });
    });
    connect(m_controller, &LaunchController::headlessAccountRecovery, this, [this](const QString& accountId) {
        if (accountId.isEmpty()) {
            m_accountRecovery = { { "action", "signIn" } };
        } else {
            m_accountRecovery = { { "action", "reauthenticate" }, { "accountId", accountId } };
        }
    });
    connect(m_controller, &Task::finished, this, [this] { finish(m_controller->failReason()); });

    // Let the caller register the request and send its acknowledgement before any events.
    QMetaObject::invokeMethod(this, &LaunchSession::beginLaunch, Qt::QueuedConnection);
    return {};
}

void LaunchSession::beginLaunch()
{
    if (m_finished) {
        return;
    }
    // Let each embedded window initialize before the next JVM competes for graphics resources.
    // A delayed or unsupported game window must not block the rest of the environment indefinitely.
    for (const auto& other : std::as_const(m_earlierPlayers)) {
        if (other && !other->m_finished && (!other->m_startup.isValid() || other->m_startup.elapsed() < 60000) &&
            !QFileInfo::exists(other->m_readyPath)) {
            if (m_lastProgress.isEmpty()) {
                m_lastProgress = {
                    { "type", "progress" },
                    { "message", tr("Waiting for the previous player’s window") },
                    { "current", 0 },
                    { "total", -1 },
                };
                emit launchEvent(m_lastProgress);
            }
            QTimer::singleShot(100, this, &LaunchSession::beginLaunch);
            return;
        }
    }
    m_earlierPlayers.clear();
    if (!m_instance || !m_instance->canLaunch()) {
        finish(tr("The requested Minecraft instance is unavailable or already running."));
        return;
    }
    m_startup.start();
    m_controller->start();
}

void LaunchSession::frontendDisconnected()
{
    if (m_reportedStarted && m_launch && m_launch->pid() > 0 && m_options.contains("agentPath")) {
        // The native agent observes the frontend's exit and asks Minecraft to
        // close normally so it can save. Bound the wait for a stalled JVM.
        QTimer::singleShot(20000, this, [this] { cancel(); });
    } else {
        cancel();
    }
}

bool LaunchSession::cancel()
{
    if (!m_controller || m_finished) {
        return false;
    }
    if (m_controller->getState() == Task::State::Inactive) {
        finish(tr("Aborted"));
        return true;
    }
    return m_controller->abort();
}

bool LaunchSession::respond(const QString& promptId, const QJsonValue& response)
{
    const auto choice = response.toString();
    if (m_promptId.isEmpty() || promptId != m_promptId) {
        return false;
    }
    if (!m_promptReply) {
        if (choice == "cancel") {
            return cancel();
        }
        if ((choice != "continue" && choice != "continue_without_profiler") ||
            !m_controller->proceedWithProfiler(choice == "continue_without_profiler")) {
            return false;
        }
        m_promptId.clear();
        reportStarted(m_launch->pid());
        return true;
    }
    if (choice != "continue" && choice != "cancel") {
        return false;
    }
    if (choice == "cancel") {
        return cancel();
    }
    const auto reply = std::exchange(m_promptReply, {});
    m_promptId.clear();
    reply(true);
    return true;
}

void LaunchSession::observeLaunch(LaunchTask* launch)
{
    m_launch = launch;
    connect(launch, &LaunchTask::processStarted, this, [this] {
        m_processStarted = true;
        m_progressTimer.stop();
        m_subtasks.clear();
    });
    launch->setConfirmationHandler(
        [session = QPointer(this)](const QString& title, const QString& message, std::function<void(bool)> reply) {
            if (session) {
                session->requestConfirmation(title, message, std::move(reply));
            } else {
                reply(false);
            }
        });
    connect(launch, &LaunchTask::stepStarted, this, [this](Task* step) {
        m_step = step;
        if (m_options.value("interactiveDownloads").toBool() && step->canAbort()) {
            step->setDownloadRetryHandler([session = QPointer(this)](const QList<DownloadFailure>& failures, std::function<void()> retry) {
                if (!session || session->m_finished) {
                    return;
                }
                session->m_promptId = QUuid::createUuid().toString(QUuid::WithoutBraces);
                session->m_promptReply = [retry = std::move(retry)](bool proceed) {
                    if (proceed) {
                        retry();
                    }
                };
                emit session->launchEvent({
                    { "type", "download_failure" },
                    { "promptId", session->m_promptId },
                    { "failures", session->downloadDetails(failures) },
                });
            });
        }
        observeStep(step);
    });
    connect(launch, &LaunchTask::processStarted, this, [this](qint64 pid) {
        if (!m_profiled) {
            reportStarted(pid);
        }
    });
    connect(launch, &LaunchTask::logMessage, this, [this, launch](const QString& line, MessageLevel level) {
        emit launchEvent({ { "type", "log" }, { "message", launch->censorPrivateInfo(line) }, { "level", level.toString() } });
    });
    reportProgress();
}

void LaunchSession::reportStarted(qint64 pid)
{
    m_reportedStarted = true;
    emit launchEvent({
        { "type", "started" },
        { "pid", pid },
        { "hideLauncher", m_instance->settings()->get("CloseAfterLaunch").toBool() },
        { "quitAfterGameStop", m_instance->settings()->get("QuitAfterGameStop").toBool() },
    });
}

void LaunchSession::observeStep(Task* step)
{
    m_currentStep = step;
    m_subtasks.clear();
    m_stepProgress.reset();
    if (m_processStarted) {
        return;
    }
    const auto scheduleProgress = [this, step] {
        if (m_currentStep == step && !m_finished && !m_processStarted && !m_progressTimer.isActive()) {
            m_progressTimer.start();
        }
    };
    connect(step, &Task::status, this, scheduleProgress);
    connect(step, &Task::details, this, scheduleProgress);
    connect(step, &Task::progress, this, [this, step, scheduleProgress](qint64 current, qint64 total) {
        if (m_currentStep == step) {
            m_stepProgress.emplace(current, total);
            scheduleProgress();
        }
    });
    connect(step, &Task::stepProgress, this, [this, step, scheduleProgress](const TaskStepProgress& progress) {
        if (m_currentStep != step || m_finished || m_processStarted) {
            return;
        }
        const auto row = std::ranges::find(m_subtasks, progress.uid, &TaskStepProgress::uid);
        if (progress.isDone()) {
            if (row != m_subtasks.end()) {
                m_subtasks.erase(row);
            }
        } else if (row != m_subtasks.end()) {
            *row = progress;
        } else {
            m_subtasks.append(progress);
        }
        scheduleProgress();
    });
    scheduleProgress();
}

QString LaunchSession::progressText(QString text) const
{
    // Request status may contain a private URL. The launch pane only needs the
    // artifact name. Keep credentials, query parameters and directories out.
    static const QRegularExpression s_urlPattern(QStringLiteral(R"((?:https?|file)://[^\r\n]+)"));
    const auto url = s_urlPattern.match(text);
    if (url.hasMatch()) {
        const auto file = QUrl(url.captured()).fileName(QUrl::FullyEncoded);
        text.replace(url.capturedStart(), url.capturedLength(), file.isEmpty() ? tr("download") : file);
    }
    return m_launch->censorPrivateInfo(text);
}

void LaunchSession::reportProgress()
{
    if (!m_launch || m_finished || m_processStarted) {
        return;
    }
    QJsonArray subtasks;
    for (const auto& task : std::as_const(m_subtasks)) {
        subtasks.append(QJsonObject{
            { "id", task.uid.toString(QUuid::WithoutBraces) },
            { "message", task.status.isEmpty() ? tr("Working…") : progressText(task.status) },
            { "details", progressText(task.details) },
            { "current", task.current },
            { "total", task.total },
        });
    }
    const auto status = m_currentStep ? m_currentStep->getStatus() : QString();
    const auto [current, total] = m_stepProgress.value_or(std::pair<qint64, qint64>{ 0, -1 });
    QJsonObject progress{
        { "type", "progress" },
        { "message", status.isEmpty() ? tr("Preparing Minecraft") : progressText(status) },
        { "details", m_currentStep ? progressText(m_currentStep->getDetails()) : QString() },
        { "current", current },
        { "total", total },
        { "subtasks", subtasks },
    };
    if (progress != m_lastProgress) {
        m_lastProgress = std::move(progress);
        emit launchEvent(m_lastProgress);
    }
}

void LaunchSession::requestConfirmation(const QString& title, const QString& message, std::function<void(bool)> reply)
{
    m_promptId = QUuid::createUuid().toString(QUuid::WithoutBraces);
    m_promptReply = std::move(reply);
    emit launchEvent({
        { "type", "prompt" },
        { "promptId", m_promptId },
        { "title", m_launch->censorPrivateInfo(title) },
        { "message", m_launch->censorPrivateInfo(message) },
        { "choices", QJsonArray{ "continue", "cancel" } },
    });
}

QJsonArray LaunchSession::downloadDetails(const QList<DownloadFailure>& failures) const
{
    QJsonArray details;
    for (const auto& failure : failures) {
        details.append(QJsonObject{
            { "file", m_launch->censorPrivateInfo(failure.file) },
            { "url", m_launch->censorPrivateInfo(failure.url) },
            { "reason", m_launch->censorPrivateInfo(failure.reason) },
            { "errorCode", failure.errorCode },
        });
    }
    return details;
}

void LaunchSession::finish(const QString& error)
{
    if (m_finished) {
        return;
    }
    m_finished = true;
    m_progressTimer.stop();
    m_promptReply = {};
    m_promptId.clear();
    const int exitCode = m_launch ? m_launch->processExitCode() : -1;
    QJsonObject payload{ { "type", "exited" }, { "exitCode", exitCode } };
    QJsonArray failures;
    if (m_launch && m_launch->getState() == Task::State::Failed && m_step && m_step->getState() == Task::State::Failed) {
        failures = downloadDetails(m_step->downloadFailures());
    }
    if (!failures.isEmpty()) {
        payload.insert("downloadFailures", failures);
        payload.insert("error", tr("Minecraft could not download all required files."));
    } else if (!error.isEmpty()) {
        payload.insert("error", error);
    }
    if (!m_accountRecovery.isEmpty()) {
        payload.insert("accountRecovery", m_accountRecovery);
    }
    emit launchEvent(payload);
    emit finished();
}

}  // namespace Sheep
