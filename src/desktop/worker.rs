use std::{env, sync::mpsc, thread};

use eframe::egui;
use tagtime::{Action, ApiError, AuthRequest, Dashboard, Session, http_client, parse_origin};
use tokio::{runtime, sync::mpsc as tokio_mpsc};

pub enum Request {
    SignIn(AuthRequest),
    Load(usize),
    Change { action: Action, page: usize },
    SignOut,
}

pub struct Home {
    pub page: usize,
    pub dashboard: Dashboard,
}

pub enum Reply {
    SignedIn {
        email: String,
        home: Result<Home, ApiError>,
    },
    ConfirmEmail,
    Loaded(Home),
    Saved(Result<Home, ApiError>),
    SignedOut,
    Failed(ApiError),
    Unavailable(String),
}

pub struct Worker {
    pub requests: tokio_mpsc::UnboundedSender<Request>,
    pub replies: mpsc::Receiver<Reply>,
}

impl Worker {
    pub fn start(ctx: egui::Context) -> std::io::Result<Self> {
        let (requests, mut inbox) = tokio_mpsc::unbounded_channel();
        let (outbox, replies) = mpsc::channel();
        thread::Builder::new()
            .name("tagtime-supabase".to_owned())
            .spawn(move || {
                let reply = |reply| {
                    let _ = outbox.send(reply);
                    ctx.request_repaint();
                };
                let runtime = match runtime::Builder::new_current_thread().enable_all().build() {
                    Ok(runtime) => runtime,
                    Err(_) => {
                        reply(Reply::Unavailable(
                            "Не удалось запустить сетевой модуль.".to_owned(),
                        ));
                        return;
                    }
                };
                runtime.block_on(async {
                    let client = match http_client() {
                        Ok(client) => client,
                        Err(_) => {
                            reply(Reply::Unavailable(
                                "Не удалось настроить соединение с Supabase.".to_owned(),
                            ));
                            return;
                        }
                    };
                    let allowed_origin = match env::var("TAGTIME_SUPABASE_ORIGIN")
                        .ok()
                        .map(|url| parse_origin(&url))
                        .transpose()
                    {
                        Ok(origin) => origin,
                        Err(error) => {
                            reply(Reply::Unavailable(error.message.to_owned()));
                            return;
                        }
                    };

                    let mut session = None;
                    while let Some(request) = inbox.recv().await {
                        let outcome = match request {
                            Request::SignIn(input) => {
                                match Session::authenticate(&client, allowed_origin.as_ref(), input)
                                    .await
                                {
                                    Ok(Some(next)) => {
                                        let email = next.email.clone();
                                        let home = load(&next, 0).await;
                                        session = Some(next);
                                        Ok(Reply::SignedIn { email, home })
                                    }
                                    Ok(None) => Ok(Reply::ConfirmEmail),
                                    Err(error) => Err(error),
                                }
                            }
                            Request::Load(page) => match session.as_ref() {
                                Some(session) => load(session, page).await.map(Reply::Loaded),
                                None => Err(ApiError::unauthorized()),
                            },
                            Request::Change { action, page } => match session.as_ref() {
                                Some(session) => match session.apply(action).await {
                                    Ok(()) => Ok(Reply::Saved(load(session, page).await)),
                                    Err(error) => Err(error),
                                },
                                None => Err(ApiError::unauthorized()),
                            },
                            Request::SignOut => {
                                if let Some(session) = session.take() {
                                    session.logout().await;
                                }
                                Ok(Reply::SignedOut)
                            }
                        };
                        reply(outcome.unwrap_or_else(Reply::Failed));
                    }
                });
            })?;
        Ok(Self { requests, replies })
    }
}

async fn load(session: &Session, mut page: usize) -> Result<Home, ApiError> {
    loop {
        let dashboard = session.dashboard(page).await?;
        if page == 0 || !dashboard.history.is_empty() {
            return Ok(Home { page, dashboard });
        }
        page -= 1;
    }
}
