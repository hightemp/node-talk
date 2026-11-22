// Dumps golden protocol-v1 fixtures produced by the real 0.1.9 codec
// (src/net/Protocol.cpp + QJsonDocument). Each JSON object below is built
// exactly like the corresponding call site in src/net/*.cpp, with fixed
// values. Consumed by crates/nodetalk-core tests (T-505).
//
//   cmake -S legacy/qt -B legacy/qt/build -DNODETALK_BUILD_TOOLS=ON
//   legacy/qt/build/dump_v1_fixtures crates/nodetalk-core/tests/fixtures/v1
// Plain C string keys keep the call-site mirroring readable.
#undef QT_NO_CAST_FROM_ASCII
#include "net/Protocol.h"

#include <QCoreApplication>
#include <QDir>
#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>

using namespace nodetalk::net;

namespace {
const QString kPeerId = QStringLiteral("550e8400-e29b-41d4-a716-446655440000");
const QString kFp     = QStringLiteral("00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff");
const QString kMsgId  = QStringLiteral("6f1c2d3e-4a5b-4c6d-8e7f-9a0b1c2d3e4f");
const QString kXferId = QStringLiteral("0b7e1c2a-3d4f-4a5b-9c6d-7e8f9a0b1c2d");
const qint64  kTs     = 1736900000;
constexpr int kProto  = 1;
const QString kAppVer = QStringLiteral("0.1.9");

QString g_dir;

void put(const QString& name, const QByteArray& bytes)
{
    QFile f(g_dir + QLatin1Char('/') + name);
    if (!f.open(QIODevice::WriteOnly)) qFatal("cannot write %s", qPrintable(f.fileName()));
    f.write(bytes);
}
void jsonFrame(const QString& name, const QJsonObject& o) { put(name + QStringLiteral(".frame"), encodeJson(o)); }
void datagram(const QString& name, const QJsonObject& o)
{
    put(name + QStringLiteral(".datagram"), QJsonDocument(o).toJson(QJsonDocument::Compact));
}
} // namespace

int main(int argc, char** argv)
{
    QCoreApplication app(argc, argv);
    if (argc < 2) qFatal("usage: dump_v1_fixtures <out-dir>");
    g_dir = QString::fromLocal8Bit(argv[1]);
    QDir().mkpath(g_dir);

    // PeerLink.cpp
    jsonFrame("hello", {{"type", msg::kHello}, {"proto", kProto}, {"peer_id", kPeerId},
                    {"fingerprint", kFp}, {"nick", QStringLiteral("alice@laptop")}, {"app_version", kAppVer}});
    jsonFrame("hello_ack", {{"type", msg::kHelloAck}, {"proto", kProto}, {"peer_id", kPeerId},
                        {"fingerprint", kFp}, {"nick", QStringLiteral("bob")}, {"app_version", kAppVer}});
    jsonFrame("bye", {{"type", msg::kBye}});
    // PeerManager.cpp
    jsonFrame("text", {{"type", msg::kText}, {"msg_id", kMsgId}, {"ts", kTs}, {"body", QStringLiteral("hi")}});
    jsonFrame("text_unicode", {{"type", msg::kText}, {"msg_id", kMsgId}, {"ts", kTs},
                           {"body", QStringLiteral("Привет 👋\n\"quoted\"\t\\ </tag>")}});
    jsonFrame("text_ack_delivered", {{"type", msg::kTextAck}, {"msg_id", kMsgId}, {"status", QStringLiteral("delivered")}});
    jsonFrame("text_ack_read", {{"type", msg::kTextAck}, {"msg_id", kMsgId}, {"status", QStringLiteral("read")}});
    jsonFrame("typing_on", {{"type", msg::kTyping}, {"active", true}});
    jsonFrame("typing_off", {{"type", msg::kTyping}, {"active", false}});
    // FileTransferManager.cpp
    jsonFrame("file_offer", {{"type", msg::kFileOffer}, {"xfer_id", kXferId}, {"name", QStringLiteral("report.pdf")},
                         {"size", static_cast<double>(4823917)}, {"mime", QStringLiteral("application/pdf")},
                         {"sha256", QStringLiteral("9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08")},
                         {"chunk_size", 65536}, {"chunks", 74}});
    jsonFrame("file_offer_large", {{"type", msg::kFileOffer}, {"xfer_id", kXferId}, {"name", QStringLiteral("disk.img")},
                               {"size", static_cast<double>(6442450944LL)}, {"mime", QStringLiteral("")},
                               {"sha256", QStringLiteral("")}, {"chunk_size", 65536}, {"chunks", 98304}});
    jsonFrame("file_accept", {{"type", msg::kFileAccept}, {"xfer_id", kXferId}, {"resume_offset", 0.0}});
    jsonFrame("file_accept_resume", {{"type", msg::kFileAccept}, {"xfer_id", kXferId}, {"resume_offset", 1048576.0}});
    jsonFrame("file_reject", {{"type", msg::kFileReject}, {"xfer_id", kXferId}, {"reason", QStringLiteral("rejected")}});
    jsonFrame("file_pause", {{"type", msg::kFilePause}, {"xfer_id", kXferId}});
    jsonFrame("file_resume", {{"type", msg::kFileResume}, {"xfer_id", kXferId}});
    jsonFrame("file_chunk_req", {{"type", msg::kFileChunkReq}, {"xfer_id", kXferId}, {"index", 12}});
    jsonFrame("file_chunk_meta", {{"type", msg::kFileChunkMeta}, {"xfer_id", kXferId}, {"index", 12}, {"size", 5}});
    put("file_chunk_body.frame", encodeBinary(QByteArray("\x00\x01\x02\xfe\xff", 5)));
    jsonFrame("file_complete", {{"type", msg::kFileComplete}, {"xfer_id", kXferId}, {"ok", true}, {"sha256_ok", true}});
    jsonFrame("file_complete_failed", {{"type", msg::kFileComplete}, {"xfer_id", kXferId}, {"ok", false}, {"sha256_ok", false}});
    // DiscoveryService.cpp (UDP datagrams: raw compact JSON, no framing)
    datagram("announce", {{"type", msg::kAnnounce}, {"proto", kProto}, {"peer_id", kPeerId}, {"fingerprint", kFp},
                          {"nick", QStringLiteral("alice@laptop")}, {"tcp_port", 45823}, {"ts", kTs},
                          {"app_version", kAppVer}});
    datagram("announce_bye", {{"type", msg::kAnnounce}, {"subtype", QStringLiteral("bye")}, {"peer_id", kPeerId}});
    return 0;
}
