use warp::Filter;
use futures::{StreamExt, SinkExt};
use warp::ws::{Message, WebSocket};
use tokio::sync::broadcast;
use serde::{Serialize, Deserialize};

#[derive(Serialize, Deserialize, Debug, Clone)]
struct Edit {
    content: String,
    cursor_position: usize,
}

async fn user_connected(ws: WebSocket, tx: broadcast::Sender<Edit>) {
    let (mut user_ws_tx, mut user_ws_rx) = ws.split();
    let mut rx = tx.subscribe();

    //forward edits from broadcast channel to this client
    let send_task = tokio::spawn(async move {
        while let Ok(edit) = rx.recv().await {
            if let Ok(msg) = serde_json::to_string(&edit) {
                if user_ws_tx.send(Message::text(msg)).await.is_err() {
                    break; // client disconnected
                }
            }
        }
    });

    //receive edits from this client and broadcast them
    let tx2 = tx.clone();
    let recv_task = tokio::spawn(async move {
        while let Some(result) = user_ws_rx.next().await {
            if let Ok(msg) = result {
                if msg.is_text() {
                    if let Ok(edit) = serde_json::from_str::<Edit>(msg.to_str().unwrap()) {
                        let _ = tx2.send(edit);
                    }
                }
            } else {
                break;
            }
        }
    });

    //Run until either task finishes
    tokio::select! {
        _ = send_task => {},
        _ = recv_task => {},
    }
}

#[tokio::main]
async fn main() {
    //Broadcast channel for edits
    let (tx, _rx) = broadcast::channel(100);

    //WebSocket route
    let ws_route = warp::path("ws")
        .and(warp::ws())
        .and(warp::any().map(move || tx.clone()))
        .map(|ws: warp::ws::Ws, tx| {
            ws.on_upgrade(move |socket| user_connected(socket, tx))
        });

    //Serve static HTML for testing
    let html_route = warp::path::end()
        .and(warp::fs::file("static/index.html"));

    let routes = ws_route.or(html_route);

    println!("Server running at http://127.0.0.1:3030");
    warp::serve(routes).run(([127, 0, 0, 1], 3030)).await;
}
