// SPDX-License-Identifier: GPL-3.0-only
#include <QTemporaryDir>
#include <QTest>

#include "modplatform/modrinth/OverrideUpdate.h"

namespace {
using namespace ModrinthOverrides;

class OverrideUpdateTest : public QObject {
    Q_OBJECT

   private slots:
    static void unchangedLocal()
    {
        QCOMPARE(decide("old", "old", "new", false), Action::Apply);
        QCOMPARE(decide("old", "old", {}, false), Action::Apply);
        QCOMPARE(decide({}, {}, "new", false), Action::Apply);
        QCOMPARE(decide("old", "same", "same", false), Action::Apply);
    }

    static void unchangedPack()
    {
        QCOMPARE(decide("old", "edited", "old", false), Action::Keep);
        QCOMPARE(decide("old", {}, "old", false), Action::Keep);
    }

    static void conflictingChanges()
    {
        QCOMPARE(decide("old", "edited", "new", false), Action::Review);
        QCOMPARE(decide("old", "edited", {}, false), Action::Review);
        QCOMPARE(decide("old", {}, "new", false), Action::Review);
        QCOMPARE(decide({}, "local", "new", false), Action::Review);
    }

    static void missingHistory()
    {
        QCOMPARE(decide({}, "local", {}, true), Action::Review);
        QCOMPARE(decide({}, {}, "new", true), Action::Review);
        QCOMPARE(decide({}, "same", "same", true), Action::Apply);
        QVERIFY(!validHash(QString(64, 'x')));
        QVERIFY(!validHash("abc"));
    }

    static void persistedHistory()
    {
        const QTemporaryDir dir;
        QVERIFY(dir.isValid());
        QVERIFY(!digest(dir.path()));
        const auto path = dir.filePath("example");
        QCOMPARE(digest(path).value_or("error"), QString{});
        QFile file(path);
        QVERIFY(file.open(QIODevice::WriteOnly));
        QCOMPARE(file.write("abc"), 3);
        file.close();
        const auto hash = digest(path).value_or(QString{});
        QVERIFY(validHash(hash));
        QCOMPARE(hash, QString("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"));
        const QJsonObject expected{ { "config/example", hash } };
        QVERIFY(save(QDir(dir.path()), expected));
        QFile history(dir.filePath(g_baseline));
        QVERIFY(history.open(QIODevice::ReadOnly));
        QCOMPARE(QJsonDocument::fromJson(history.readAll()).object(), expected);
    }
};

}  // namespace

// CMake renames this entry point for the shared test driver.
extern int main(int argc, char** argv);
QTEST_GUILESS_MAIN(OverrideUpdateTest)
#include "OverrideUpdate_test.moc"
