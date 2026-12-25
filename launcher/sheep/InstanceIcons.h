// SPDX-License-Identifier: GPL-3.0-only
#pragma once

#include <QJsonArray>
#include <QJsonObject>

class QImage;

namespace Sheep {

QJsonArray customInstanceIcons();
QString currentInstanceIconKey(const QString& key);
bool isBuiltInIcon(const QString& key);
bool isCustomInstanceIcon(const QString& key);
QImage loadInstanceIcon(const QString& key);
QJsonObject instanceIcons(const QString& method, const QJsonObject& params, QString& error);

}
