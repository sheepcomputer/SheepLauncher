/* Copyright 2013-2021 MultiMC Contributors
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

#pragma once

#include <QCollator>
#include <QLocale>

#include "BaseInstance.h"

class InstanceSort {
   public:
    InstanceSort() : m_names(QLocale::system())
    {
        m_names.setNumericMode(true);
        m_names.setCaseSensitivity(Qt::CaseInsensitive);
    }

    bool lessThan(const BaseInstance& left, const BaseInstance& right, const QString& mode) const
    {
        return lessThan(left.name(), left.lastLaunch(), left.totalTimePlayed(), right.name(), right.lastLaunch(), right.totalTimePlayed(),
                        mode);
    }

    bool beforeNew(const BaseInstance& existing, const QString& name, const QString& mode) const
    {
        return !lessThan(name, 0, 0, existing.name(), existing.lastLaunch(), existing.totalTimePlayed(), mode);
    }

   private:
    bool lessThan(const QString& leftName,
                  qint64 leftLaunch,
                  int64_t leftPlaytime,
                  const QString& rightName,
                  qint64 rightLaunch,
                  int64_t rightPlaytime,
                  const QString& mode) const
    {
        if (mode == "LastLaunch") {
            return leftLaunch > rightLaunch;
        }
        if (mode == "Playtime" && leftPlaytime != rightPlaytime) {
            return leftPlaytime > rightPlaytime;
        }
        return m_names.compare(leftName, rightName) < 0;
    }

    QCollator m_names;
};
