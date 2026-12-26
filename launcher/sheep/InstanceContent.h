// SPDX-License-Identifier: GPL-3.0-only
#pragma once

#include <QJsonObject>
#include <QList>
#include <QSet>
#include <cstdint>
#include <functional>
#include <memory>

#include "minecraft/MinecraftInstance.h"

class QFile;
class QObject;

namespace Sheep {

enum class PackSupport : std::uint8_t { None, Texture, Resource };
PackSupport minecraftPackSupport(const QString& version);
PackSupport instancePackSupport(const MinecraftInstance& instance, const QString& version);

QSet<QString> installedModrinthMods(MinecraftInstance* instance, QString& error);
QJsonObject instanceResourceTarget(const QJsonObject& params, QString& error);
std::unique_ptr<QFile> openLauncherLog(const QString& dataRoot, QString& error);
QJsonObject launcherLogs(const QJsonObject& params, QString& error);
QJsonObject instanceContent(MinecraftInstance* instance, const QJsonObject& params, QString& error);
QList<QPair<QString, QByteArray>> instanceUploadPayload(MinecraftInstance* instance, const QJsonObject& params, QString& error);
void pingInstanceServers(MinecraftInstance* instance,
                         QObject* owner,
                         const std::function<void(QJsonObject)>& progress,
                         std::function<void(QJsonObject, QString)> reply);

}  // namespace Sheep
