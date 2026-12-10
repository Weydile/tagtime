use std::{net::IpAddr, time::Duration};

use axum::http::StatusCode;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use reqwest::{Client, Method, Response, Url};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

use crate::ApiError;

#[derive(Clone)]
pub struct Supabase {
    client: Client,
    origin: Url,
    key: String,
}

#[derive(Serialize)]
struct PasswordCredentials<'a> {
    email: &'a str,
    password: &'a str,
}

#[derive(Deserialize)]
pub struct Tokens {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_in: u64,
}

impl Supabase {
    pub fn connect(
        client: Client,
        project_url: &str,
        key: &str,
        allowed_origin: Option<&Url>,
    ) -> Result<Self, ApiError> {
        let origin = parse_origin(project_url)?;
        let hosted = origin.scheme() == "https"
            && origin.port().is_none()
            && origin.host_str().is_some_and(|host| {
                host.strip_suffix(".supabase.co").is_some_and(|project| {
                    !project.is_empty()
                        && project
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
                })
            });
        if !hosted && allowed_origin != Some(&origin) {
            return Err(ApiError::bad(
                "Укажите HTTPS-адрес проекта вида https://example.supabase.co.",
            ));
        }

        let key = key.trim();
        if key.len() > 4096 || !public_key(key) {
            return Err(ApiError::bad(
                "Нужен публичный ключ Supabase: publishable или legacy anon.",
            ));
        }
        Ok(Self {
            client,
            origin,
            key: key.to_owned(),
        })
    }

    pub async fn login(&self, email: &str, password: &str) -> Result<Tokens, ApiError> {
        self.auth_json(
            "token?grant_type=password",
            PasswordCredentials { email, password },
        )
        .await
    }

    pub async fn signup(&self, email: &str, password: &str) -> Result<Option<Tokens>, ApiError> {
        #[derive(Deserialize)]
        struct Signup {
            #[serde(flatten)]
            tokens: Option<Tokens>,
        }
        let result: Signup = self
            .auth_json("signup", PasswordCredentials { email, password })
            .await?;
        Ok(result.tokens)
    }

    pub async fn refresh(&self, refresh_token: &str) -> Result<Tokens, ApiError> {
        self.auth_json(
            "token?grant_type=refresh_token",
            json!({ "refresh_token": refresh_token }),
        )
        .await
    }

    pub async fn logout(&self, token: &str) {
        let _ = self
            .client
            .post(self.endpoint("auth/v1/logout?scope=local"))
            .header("apikey", &self.key)
            .bearer_auth(token)
            .timeout(Duration::from_secs(3))
            .send()
            .await;
    }

    async fn auth_json<T: DeserializeOwned>(
        &self,
        path: &str,
        body: impl Serialize,
    ) -> Result<T, ApiError> {
        let response = self
            .client
            .post(self.endpoint(&format!("auth/v1/{path}")))
            .header("apikey", &self.key)
            .json(&body)
            .send()
            .await
            .map_err(ApiError::network)?;
        let status = response.status();
        if status.is_success() {
            return response.json().await.map_err(ApiError::network);
        }

        let error = response.json::<Value>().await.unwrap_or_default();
        let message = match error["error_code"].as_str() {
            Some("email_not_confirmed") => "Подтвердите email и войдите снова.",
            Some("weak_password") => "Придумайте более надёжный пароль.",
            Some("user_already_exists" | "email_exists") => "Этот email уже зарегистрирован.",
            Some("signup_disabled") => "Регистрация отключена в настройках Supabase.",
            Some("invalid_credentials") => "Неверный email или пароль.",
            _ if status == StatusCode::TOO_MANY_REQUESTS => {
                "Слишком много попыток. Повторите позже."
            }
            _ if status == StatusCode::UNAUTHORIZED => "Проверьте публичный ключ Supabase.",
            _ if status.is_client_error() => "Supabase отклонил запрос авторизации.",
            _ => "Supabase Auth временно недоступен.",
        };
        Err(ApiError::new(status, message))
    }

    pub async fn select<T: DeserializeOwned>(
        &self,
        token: &str,
        resource: &str,
        query: &[(&str, &str)],
    ) -> Result<T, ApiError> {
        self.rest(Method::GET, token, resource, query, None::<()>)
            .await?
            .json()
            .await
            .map_err(ApiError::network)
    }

    pub async fn mutate(
        &self,
        method: Method,
        token: &str,
        resource: &str,
        query: &[(&str, &str)],
        body: Option<Value>,
    ) -> Result<(), ApiError> {
        self.rest(method, token, resource, query, body).await?;
        Ok(())
    }

    async fn rest(
        &self,
        method: Method,
        token: &str,
        resource: &str,
        query: &[(&str, &str)],
        body: Option<impl Serialize>,
    ) -> Result<Response, ApiError> {
        let mut request = self
            .client
            .request(method, self.endpoint(&format!("rest/v1/{resource}")))
            .header("apikey", &self.key)
            .bearer_auth(token)
            .header("accept-profile", "tagtime")
            .header("content-profile", "tagtime")
            .header("prefer", "return=minimal, missing=default")
            .query(query);
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await.map_err(ApiError::network)?;
        let status = response.status();
        if status.is_success() {
            return Ok(response);
        }
        let error = response.json::<Value>().await.unwrap_or_default();
        let message = match error["code"].as_str() {
            Some("PGRST106" | "PGRST205" | "42P01") => {
                "Выполните SQL-миграцию и добавьте tagtime в Exposed schemas проекта Supabase."
            }
            Some("42703" | "PGRST202" | "PGRST204") => {
                "Обновите базу Tagtime: выполните новую SQL-миграцию в Supabase."
            }
            Some("23505") => "Такое имя уже используется или таймер уже запущен.",
            Some("22023") if resource == "rpc/set_active_start" => {
                "Начало таймера не может быть в будущем."
            }
            Some("22023" | "22007" | "22008" | "23514") => {
                "Проверьте время: конец записи не раньше начала и не в будущем."
            }
            Some("P0002") if resource == "rpc/set_active_start" => {
                "Таймер уже остановлен. Обновите данные."
            }
            Some("P0002") => "Запись не найдена. Обновите историю.",
            Some("23503") if resource == "entries" || resource == "rpc/update_entry" => {
                "Выбранный тег или проект недоступен."
            }
            Some("23503") => "Сначала удалите связанные записи времени.",
            _ if status == StatusCode::UNAUTHORIZED => "Сессия истекла. Войдите снова.",
            _ => "Не удалось сохранить или загрузить данные Supabase.",
        };
        Err(ApiError::new(status, message))
    }

    fn endpoint(&self, path: &str) -> Url {
        self.origin.join(path).expect("internal relative API path")
    }
}

pub fn parse_origin(raw: &str) -> Result<Url, ApiError> {
    let url = Url::parse(raw.trim()).map_err(|_| ApiError::bad("Проверьте адрес Supabase."))?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.path() != "/"
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(ApiError::bad("Укажите только адрес проекта Supabase."));
    }
    if url.scheme() == "http" {
        let local = url.host_str().is_some_and(|host| {
            host == "localhost"
                || host
                    .trim_matches(['[', ']'])
                    .parse::<IpAddr>()
                    .is_ok_and(|ip| ip.is_loopback())
        });
        if !local {
            return Err(ApiError::bad("Подключение к Supabase требует HTTPS."));
        }
    }
    Ok(url)
}

fn public_key(key: &str) -> bool {
    if let Some(suffix) = key.strip_prefix("sb_publishable_") {
        return !suffix.is_empty()
            && suffix
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'));
    }
    let parts: Vec<_> = key.split('.').collect();
    if parts.len() != 3 || parts.iter().any(|part| part.is_empty()) {
        return false;
    }
    let Ok(claims) = URL_SAFE_NO_PAD.decode(parts[1]) else {
        return false;
    };
    serde_json::from_slice::<Value>(&claims).is_ok_and(|claims| claims["role"] == "anon")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_secret_keys() {
        assert!(public_key("sb_publishable_example"));
        assert!(!public_key("sb_secret_example"));
        assert!(public_key("x.eyJyb2xlIjoiYW5vbiJ9.x"));
        assert!(!public_key("x.eyJyb2xlIjoic2VydmljZV9yb2xlIn0.x"));
    }

    #[test]
    fn permits_http_only_for_loopback() {
        for url in [
            "http://localhost:54321",
            "http://127.0.0.1:54321",
            "http://[::1]:54321",
            "https://supabase.example.org",
        ] {
            assert!(parse_origin(url).is_ok());
        }
        for url in [
            "http://supabase.example.org",
            "http://192.168.0.1:54321",
            "http://localhost.example.org",
        ] {
            assert!(parse_origin(url).is_err());
        }
    }

    #[test]
    fn prevents_using_an_arbitrary_origin() {
        let client = Client::new();
        for url in [
            "http://127.0.0.1:3000",
            "https://foo.supabase.co.example.org",
            "https://supabase.co",
            "https://foo.supabase.co/elsewhere",
            "https://user@foo.supabase.co",
        ] {
            assert!(
                Supabase::connect(client.clone(), url, "sb_publishable_example", None).is_err()
            );
        }
        assert!(
            Supabase::connect(
                client,
                "https://foo.supabase.co",
                "sb_publishable_example",
                None
            )
            .is_ok()
        );
    }
}
