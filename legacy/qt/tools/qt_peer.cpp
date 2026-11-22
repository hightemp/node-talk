// Headless NodeTalk 0.1.9 peer built from the real Qt networking classes
// (no UI). Used by the Rust interop test (crates/nodetalk-core/tests/
// interop_qt.rs, T-514). Behaviour:
//   * trusts every peer that asks, echoes texts as "echo: <text>",
//   * accepts every file offer into <data>/downloads,
//   * on a text "send-file <path>" sends that file back,
//   * prints JSON lines: ready / message / transfer.
//
//   qt_peer <data-dir> [--connect <host>:<port>] [--chunk <bytes>]
#undef QT_NO_CAST_FROM_ASCII
#include "core/EventLog.h"
#include "core/Identity.h"
#include "core/Settings.h"
#include "db/Database.h"
#include "net/DiscoveryService.h"
#include "net/FileTransferManager.h"
#include "net/PeerManager.h"
#include "net/TransportServer.h"

#include <QCoreApplication>
#include <QDir>
#include <QHostAddress>
#include <QJsonDocument>
#include <QJsonObject>
#include <QTextStream>

using namespace nodetalk;

static void emitJson(const QJsonObject& o)
{
    static QTextStream out(stdout);
    out << QJsonDocument(o).toJson(QJsonDocument::Compact) << '\n';
    out.flush();
}

static QString stateName(TransferState s)
{
    switch (s) {
    case TransferState::Pending: return "pending";
    case TransferState::Active: return "active";
    case TransferState::Paused: return "paused";
    case TransferState::Done: return "done";
    case TransferState::Failed: return "failed";
    case TransferState::Cancelled: return "cancelled";
    }
    return "unknown";
}

int main(int argc, char** argv)
{
    QCoreApplication app(argc, argv);
    const QStringList args = app.arguments();
    if (args.size() < 2) qFatal("usage: qt_peer <data-dir> [--connect host:port] [--chunk bytes]");
    const QString dir = args.at(1);
    QString connect;
    int chunk = 0;
    for (int i = 2; i + 1 < args.size(); ++i) {
        if (args.at(i) == "--connect") connect = args.at(i + 1);
        if (args.at(i) == "--chunk") chunk = args.at(i + 1).toInt();
    }
    QDir().mkpath(dir + "/downloads");

    Database db;
    if (!db.open(dir + "/nodetalk.sqlite")) qFatal("cannot open database");
    Settings settings(db);
    settings.setDisplayName("qt-robot");
    settings.setDownloadsDir(dir + "/downloads");
    settings.setDiscoveryPort(0); // keep the test off the real LAN discovery ports
    settings.setTcpPort(0);
    if (chunk > 0) settings.setChunkSize(chunk);
    Identity identity(settings);
    identity.ensure();
    EventLog events(db);

    net::TransportServer transport;
    if (!transport.start(0)) qFatal("cannot listen");
    net::DiscoveryService discovery(identity, settings, transport.localPort());
    net::PeerManager peers(db, identity, settings, events, transport, discovery);
    net::FileTransferManager transfers(db, settings, events, peers);

    QObject::connect(&peers, &net::PeerManager::trustPromptRequested, [&](const Peer& p) {
        peers.trust(p.id);
    });
    QObject::connect(&peers, &net::PeerManager::messageAppended, [&](const Message& m) {
        emitJson({{"kind", "message"}, {"direction", m.direction == MessageDirection::Incoming ? "in" : "out"},
                  {"body", m.body}, {"peer_id", m.peerId}});
        if (m.direction != MessageDirection::Incoming || m.kind != MessageKind::Text) return;
        if (m.body.startsWith("send-file ")) {
            const QString id = transfers.queueOutgoing(m.peerId, m.body.mid(10));
            emitJson({{"kind", "queued"}, {"id", id}});
        } else if (!m.body.startsWith("echo: ")) {
            peers.sendText(m.peerId, "echo: " + m.body);
        }
    });
    QObject::connect(&transfers, &net::FileTransferManager::incomingOffer, [&](const Transfer& t) {
        transfers.acceptIncoming(t.id);
    });
    QObject::connect(&transfers, &net::FileTransferManager::transferUpdated, [&](const Transfer& t) {
        emitJson({{"kind", "transfer"}, {"id", t.id}, {"name", t.fileName}, {"state", stateName(t.state)},
                  {"incoming", t.direction == TransferDirection::Incoming}, {"path", t.localPath}});
    });

    emitJson({{"kind", "ready"}, {"peer_id", identity.peerId()}, {"tcp_port", int(transport.localPort())}});
    if (!connect.isEmpty()) {
        const auto parts = connect.split(':');
        peers.connectTo(QHostAddress(parts.value(0)), quint16(parts.value(1).toUInt()));
    }
    return app.exec();
}
