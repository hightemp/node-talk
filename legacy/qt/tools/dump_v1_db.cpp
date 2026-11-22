// Creates a NodeTalk 0.1.9 database fixture with deterministic content,
// written by the real 0.1.9 storage layer (Database + repositories +
// Settings). Used by the Rust migration/import tests (T-502, T-1001).
//
//   legacy/qt/build/dump_v1_db crates/nodetalk-core/tests/fixtures/v1/nodetalk-0.1.9.sqlite
#undef QT_NO_CAST_FROM_ASCII
#include "core/Settings.h"
#include "db/Database.h"
#include "db/EventRepository.h"
#include "db/MessageRepository.h"
#include "db/PeerRepository.h"
#include "db/TransferRepository.h"

#include <QCoreApplication>
#include <QFile>

using namespace nodetalk;

int main(int argc, char** argv)
{
    QCoreApplication app(argc, argv);
    if (argc < 2) qFatal("usage: dump_v1_db <out.sqlite>");
    const QString path = QString::fromLocal8Bit(argv[1]);
    for (const char* suffix : {"", "-wal", "-shm"}) QFile::remove(path + suffix);

    {
        Database db;
        if (!db.open(path)) qFatal("cannot open %s", qPrintable(path));

        Settings s(db);
        s.setPeerId("11111111-2222-4333-8444-555555555555");
        s.setFingerprint("ffeeddccbbaa99887766554433221100ffeeddccbbaa99887766554433221100");
        s.setDisplayName("me@desk");
        s.setTcpPort(45900);
        s.setPeerTimeoutSec(30);
        s.setMaxParallelTransfers(2);
        s.setDownloadsDir("/home/me/Downloads/NodeTalk");
        s.setCloseToTray(true);
        s.setNotificationsEnabled(false);
        s.setLanguage("ru");

        PeerRepository peers(db);
        auto peer = [&](const char* id, const char* fp, const char* nick, const char* display,
                        TrustState trust, const char* ip, quint16 port, qint64 seen) {
            Peer p;
            p.id = id; p.fingerprint = fp; p.nickname = nick; p.displayName = display;
            p.trust = trust; p.lastIp = ip; p.lastPort = port; p.lastSeen = seen;
            p.createdAt = 1736800000;
            if (!peers.upsert(p)) qFatal("peer upsert failed");
        };
        peer("aaaaaaaa-0000-4000-8000-000000000001", "aa01", "alice", "Alice (office)",
             TrustState::Trusted, "192.168.1.10", 45823, 1736900000);
        peer("aaaaaaaa-0000-4000-8000-000000000002", "aa02", "bob", "",
             TrustState::Unknown, "192.168.1.11", 45824, 1736890000);
        peer("aaaaaaaa-0000-4000-8000-000000000003", "aa03", "mallory", "",
             TrustState::Blocked, "192.168.1.66", 45825, 1736880000);

        MessageRepository msgs(db);
        auto msg = [&](const char* id, const char* peerId, MessageDirection dir, const QString& body,
                       qint64 ts, MessageStatus st, MessageKind kind) {
            Message m;
            m.id = id; m.peerId = peerId; m.direction = dir; m.body = body;
            m.ts = ts; m.status = st; m.kind = kind;
            if (!msgs.insert(m)) qFatal("message insert failed");
        };
        const char* alice = "aaaaaaaa-0000-4000-8000-000000000001";
        msg("m0000001-0000-4000-8000-000000000001", alice, MessageDirection::Outgoing,
            "hello alice", 1736900001, MessageStatus::Read, MessageKind::Text);
        msg("m0000001-0000-4000-8000-000000000002", alice, MessageDirection::Incoming,
            QStringLiteral("Привет! 👋 line1\nline2"), 1736900002, MessageStatus::Delivered, MessageKind::Text);
        msg("m0000001-0000-4000-8000-000000000003", alice, MessageDirection::Outgoing,
            "unsent", 1736900003, MessageStatus::Failed, MessageKind::Text);
        msg("m0000001-0000-4000-8000-000000000004", alice, MessageDirection::Outgoing,
            QStringLiteral("📎 report.pdf (4823917 bytes)"), 1736900004, MessageStatus::Sending, MessageKind::File);
        msg("m0000001-0000-4000-8000-000000000005", "aaaaaaaa-0000-4000-8000-000000000002",
            MessageDirection::Incoming, "hi from bob", 1736890001, MessageStatus::Read, MessageKind::Text);

        TransferRepository xfers(db);
        Transfer t;
        t.id = "x0000001-0000-4000-8000-000000000001"; t.messageId = "m0000001-0000-4000-8000-000000000004";
        t.peerId = alice; t.direction = TransferDirection::Outgoing; t.fileName = "report.pdf";
        t.fileSize = 4823917; t.mime = "application/pdf";
        t.sha256 = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
        t.localPath = "/home/me/report.pdf"; t.bytesDone = 4823917; t.state = TransferState::Done;
        t.startedAt = 1736900004; t.finishedAt = 1736900010;
        if (!xfers.upsert(t)) qFatal("transfer upsert failed");
        Transfer u;
        u.id = "x0000001-0000-4000-8000-000000000002"; u.peerId = alice;
        u.direction = TransferDirection::Incoming; u.fileName = "disk.img"; u.fileSize = 6442450944LL;
        u.localPath = "/home/me/Downloads/NodeTalk/disk.img.part"; u.bytesDone = 1048576;
        u.state = TransferState::Paused; u.startedAt = 1736900020;
        if (!xfers.upsert(u)) qFatal("transfer upsert failed");

        EventRepository events(db);
        auto ev = [&](qint64 ts, int level, const char* kind, const char* peerId, const char* text) {
            Event e; e.ts = ts; e.level = level; e.kind = kind; e.peerId = peerId; e.text = text;
            if (events.insert(e) <= 0) qFatal("event insert failed");
        };
        ev(1736900000, 0, "peer_discovered", alice, "alice");
        ev(1736900005, 0, "trust_accepted", alice, "");
        ev(1736900030, 1, "file_paused", alice, "disk.img");
        ev(1736900040, 2, "file_failed", "", "checksum mismatch");
    }
    return 0;
}
