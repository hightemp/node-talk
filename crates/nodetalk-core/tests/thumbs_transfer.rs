//! T-909: pictures are offered with a thumbnail to v2 peers with the
//! `thumb` cap; v1 peers get the plain offer.
mod support;

use image::{ImageFormat, RgbImage};
use nodetalk_core::CoreEvent;
use nodetalk_core::model::{Direction, Transfer, TransferState};
use nodetalk_core::proto::v2::StaticKeys;
use nodetalk_core::store::repo;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use support::node::{self, TestNode, connected_pair};
use x25519_dalek::{PublicKey, StaticSecret};

fn keys(seed: u8) -> Arc<StaticKeys> {
    let secret = StaticSecret::from([seed; 32]);
    Arc::new(StaticKeys {
        secret: secret.to_bytes(),
        public: PublicKey::from(&secret).to_bytes(),
    })
}

fn picture(dir: &Path) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let img = RgbImage::from_fn(800, 600, |x, y| {
        image::Rgb([(x % 256) as u8, (y % 256) as u8, 90])
    });
    let path = dir.join("cat.png");
    img.save_with_format(&path, ImageFormat::Png).unwrap();
    path
}

async fn incoming_offer(n: &mut TestNode) -> Transfer {
    n.wait_for(|e| match e {
        CoreEvent::TransferUpdated { transfer }
            if transfer.direction == Direction::Incoming
                && transfer.state == TransferState::Pending =>
        {
            Some(transfer.clone())
        }
        _ => None,
    })
    .await
}

async fn stored(n: &TestNode, id: &str) -> Transfer {
    let id = id.to_owned();
    n.store
        .call(move |c| repo::transfers::get(c, &id))
        .await
        .unwrap()
        .unwrap()
}

#[tokio::test]
async fn v2_peers_get_a_thumbnail_with_the_offer() {
    let mut a = node::start_v2("a", &["b"], keys(1)).await;
    let mut b = node::start_v2("b", &["a"], keys(2)).await;
    a.discovery.send(b.announce()).await.unwrap();
    a.wait_peer("b", |p| {
        p.connected && p.shared_caps.iter().any(|c| c == "thumb")
    })
    .await;
    let sent = a
        .transfers
        .send_file("b", &picture(&a.downloads.join("out")))
        .await
        .unwrap();
    let offer = incoming_offer(&mut b).await;
    assert_eq!((offer.width, offer.height), (Some(800), Some(600)));
    let thumb = stored(&b, &offer.id).await.thumb.expect("thumbnail stored");
    assert!(thumb.len() <= nodetalk_core::thumbs::MAX_BYTES);
    assert_eq!(nodetalk_core::thumbs::check(&thumb), Some((320, 240)));
    // The sender keeps its own thumbnail too.
    assert!(stored(&a, &sent.id).await.thumb.is_some());
    // The UI sees a flag, not the bytes.
    let json = serde_json::to_value(&offer).unwrap();
    assert_eq!(json["has_thumb"], true);
}

#[tokio::test]
async fn v1_peers_get_a_plain_offer() {
    let (a, mut b) = connected_pair().await;
    a.transfers
        .send_file("b", &picture(&a.downloads.join("out")))
        .await
        .unwrap();
    let offer = incoming_offer(&mut b).await;
    assert_eq!((offer.width, offer.height, offer.thumb), (None, None, None));
}
