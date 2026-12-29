//! Stopping webrtcsrc hangs if its signaller is handling a message at the same time.

use std::net::{TcpListener, TcpStream};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use gst::glib;
use gst::prelude::*;

const RUNS: usize = 100;
// Stopping normally takes a few milliseconds.
const STOP_TIMEOUT: Duration = Duration::from_secs(10);

const WELCOME: &str = r#"{"type": "welcome", "peerId": "us"}"#;
// What the signalling server sends when another client connects or changes. The signaller locks its
// state to handle it.
const PEER_STATUS_CHANGED: &str =
    r#"{"type": "peerStatusChanged", "peerId": "other", "roles": ["listener"], "meta": null}"#;

/// A signalling server where other clients' statuses never stop changing.
fn serve(stream: TcpStream) -> tungstenite::Result<()> {
    let mut socket = tungstenite::accept(stream).expect("websocket handshake failed");
    socket.send(WELCOME.into())?;
    loop {
        socket.send(PEER_STATUS_CHANGED.into())?;
    }
}

#[test]
fn stop_while_receiving_messages() {
    gst::init().unwrap();
    gstrswebrtc::plugin_register_static().unwrap();

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let uri = format!("ws://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            // Returns an error once the client disconnects.
            thread::spawn(move || serve(stream.unwrap()));
        }
    });

    for run in 1..=RUNS {
        let src = gst::ElementFactory::make("webrtcsrc").build().unwrap();
        let signaller = src.property::<glib::Object>("signaller");
        signaller.set_property("uri", &uri);

        // The signaller sets its client-id when it gets the welcome message.
        let (connected_tx, connected_rx) = mpsc::channel();
        signaller.connect_notify(Some("client-id"), move |_, _| {
            let _ = connected_tx.send(());
        });
        src.set_state(gst::State::Playing).unwrap();
        connected_rx.recv().unwrap();

        let (stopped_tx, stopped_rx) = mpsc::channel();
        thread::spawn(move || {
            src.set_state(gst::State::Null).unwrap();
            let _ = stopped_tx.send(());
        });
        if stopped_rx.recv_timeout(STOP_TIMEOUT).is_err() {
            panic!("run {run} of {RUNS}: webrtcsrc didn't stop within {STOP_TIMEOUT:?}");
        }
    }
}
