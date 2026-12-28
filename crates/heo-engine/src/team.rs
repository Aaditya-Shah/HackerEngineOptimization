//! Team server: user accounts with roles (admin, editor, viewer), sign-in tokens and an activity log.
//! Passwords are stored as salted PBKDF2-HMAC-SHA256 hashes; sign-in tokens are stored as SHA-256 hashes.
use crate::app::{bad, ApiError, App};
use anyhow::Result;
use hmac::{Hmac, Mac};
use rand::RngCore;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

const ITER: u32 = 210_000;
pub const ROLES: &[&str] = &["admin", "editor", "viewer"];

fn pbkdf2(pw: &[u8], salt: &[u8], iter: u32) -> [u8; 32] {
    let mac = Hmac::<Sha256>::new_from_slice(pw).expect("hmac key");
    let mut m = mac.clone();
    m.update(salt);
    m.update(&1u32.to_be_bytes());
    let mut u: [u8; 32] = m.finalize().into_bytes().into();
    let mut out = u;
    for _ in 1..iter {
        let mut m = mac.clone();
        m.update(&u);
        u = m.finalize().into_bytes().into();
        for (o, x) in out.iter_mut().zip(u.iter()) { *o ^= x; }
    }
    out
}

pub fn hash_password(pw: &str) -> String {
    let mut salt = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut salt);
    format!("pbkdf2-sha256${ITER}${}${}", hex::encode(salt), hex::encode(pbkdf2(pw.as_bytes(), &salt, ITER)))
}

pub fn verify_password(pw: &str, stored: &str) -> bool {
    let p: Vec<&str> = stored.split('$').collect();
    if p.len() != 4 || p[0] != "pbkdf2-sha256" { return false; }
    let (Ok(iter), Ok(salt), Ok(want)) = (p[1].parse::<u32>(), hex::decode(p[2]), hex::decode(p[3])) else { return false };
    let got = pbkdf2(pw.as_bytes(), &salt, iter);
    got.len() == want.len() && got.iter().zip(want.iter()).fold(0u8, |a, (x, y)| a | (x ^ y)) == 0
}

fn token_hash(t: &str) -> String { hex::encode(Sha256::digest(t.as_bytes())) }

/// What a role may do. `write` = any non-GET request; `admin_only` = settings, users, publishing, deletes.
pub fn role_allows(role: &str, method: &str, path: &str) -> bool {
    if role == "admin" { return true; }
    let read = method == "GET" || method == "HEAD";
    if path == "/api/auth/logout" || path == "/api/auth/me" || path == "/api/auth/password" { return true; }
    if role == "viewer" { return read && !path.starts_with("/api/team") && path != "/mcp"; }
    // editor
    if path == "/mcp" || path.starts_with("/api/team") { return false; }
    if read { return true; }
    if path.ends_with("/publish") || path.ends_with("/rollback") { return false; }
    if path == "/api/providers/models" { return true; }
    let admin_prefixes = ["/api/settings", "/api/providers", "/api/integrations", "/api/cms/connect", "/api/deliveries", "/api/plugins", "/api/mcp/servers"];
    if admin_prefixes.iter().any(|p| path.starts_with(p)) { return false; }
    if method == "DELETE" && (path.starts_with("/api/sites/") || path.starts_with("/api/cms/")) && path.matches('/').count() == 3 { return false; }
    true
}

impl App {
    pub fn team_has_users(&self) -> Result<bool> { Ok(self.db.opt_i64("SELECT id FROM users LIMIT 1", [])?.is_some()) }

    pub fn list_users(&self) -> Result<Value> {
        Ok(Value::Array(self.db.rows("SELECT id, email, name, role, created_at, last_login, disabled FROM users ORDER BY id", [])?.into_iter().map(Value::Object).collect()))
    }

    fn check_role(r: &str) -> Result<()> { if ROLES.contains(&r) { Ok(()) } else { Err(bad("role must be admin, editor or viewer")) } }
    fn check_password(p: &str) -> Result<()> { if p.chars().count() < 10 { Err(bad("use a password of at least 10 characters")) } else { Ok(()) } }

    pub fn add_user(&self, b: &Value) -> Result<Value> {
        let email = b["email"].as_str().map(str::trim).filter(|e| e.contains('@') && e.len() > 3).ok_or_else(|| bad("a valid email is required"))?;
        let role = b["role"].as_str().unwrap_or("viewer");
        Self::check_role(role)?;
        let pw = b["password"].as_str().unwrap_or("");
        Self::check_password(pw)?;
        if self.db.opt_i64("SELECT id FROM users WHERE email=?1", [email])?.is_some() { return Err(bad("a user with this email already exists")); }
        let id = self.db.insert("INSERT INTO users (email, name, role, pass_hash, created_at) VALUES (?1,?2,?3,?4,?5)",
            rusqlite::params![email, b["name"].as_str().unwrap_or("").trim(), role, hash_password(pw), crate::now()])?;
        Ok(json!({"id": id, "email": email, "role": role}))
    }

    fn admins_left_without(&self, id: i64) -> Result<i64> {
        Ok(self.db.opt_i64("SELECT COUNT(*) FROM users WHERE role='admin' AND disabled=0 AND id<>?1", [id])?.unwrap_or(0))
    }

    pub fn update_user(&self, id: i64, b: &Value) -> Result<Value> {
        let cur = self.db.row("SELECT role, disabled FROM users WHERE id=?1", [id])?.ok_or_else(|| ApiError(404, "user not found".into()))?;
        let was_admin = cur["role"] == "admin" && cur["disabled"] == 0;
        if let Some(r) = b["role"].as_str() {
            Self::check_role(r)?;
            if was_admin && r != "admin" && self.admins_left_without(id)? == 0 { return Err(bad("keep at least one admin")); }
            self.db.exec("UPDATE users SET role=?2 WHERE id=?1", rusqlite::params![id, r])?;
        }
        if let Some(d) = b["disabled"].as_bool() {
            if d && was_admin && self.admins_left_without(id)? == 0 { return Err(bad("keep at least one admin")); }
            self.db.exec("UPDATE users SET disabled=?2 WHERE id=?1", rusqlite::params![id, d as i64])?;
            if d { self.db.exec("DELETE FROM user_tokens WHERE user_id=?1", [id])?; }
        }
        if let Some(n) = b["name"].as_str() { self.db.exec("UPDATE users SET name=?2 WHERE id=?1", rusqlite::params![id, n.trim()])?; }
        if let Some(p) = b["password"].as_str() {
            Self::check_password(p)?;
            self.db.exec("UPDATE users SET pass_hash=?2 WHERE id=?1", rusqlite::params![id, hash_password(p)])?;
            self.db.exec("DELETE FROM user_tokens WHERE user_id=?1", [id])?;
        }
        Ok(Value::Object(self.db.row("SELECT id, email, name, role, created_at, last_login, disabled FROM users WHERE id=?1", [id])?.unwrap_or_default()))
    }

    pub fn delete_user(&self, id: i64) -> Result<Value> {
        let cur = self.db.row("SELECT role, disabled FROM users WHERE id=?1", [id])?.ok_or_else(|| ApiError(404, "user not found".into()))?;
        if cur["role"] == "admin" && cur["disabled"] == 0 && self.admins_left_without(id)? == 0 && self.team_has_users()? {
            let others = self.db.opt_i64("SELECT COUNT(*) FROM users WHERE id<>?1", [id])?.unwrap_or(0);
            if others > 0 { return Err(bad("keep at least one admin")); }
        }
        Ok(json!({"deleted": self.db.exec("DELETE FROM users WHERE id=?1", [id])?}))
    }

    /// Sign in with email and password; returns a token valid for 12 hours.
    pub fn login(&self, email: &str, password: &str) -> Result<Value> {
        let row = self.db.row("SELECT id, email, name, role, pass_hash, disabled FROM users WHERE email=?1", [email.trim()])?;
        let ok = match &row { Some(r) => r["disabled"] == 0 && verify_password(password, r["pass_hash"].as_str().unwrap_or("")), None => { let _ = verify_password(password, "pbkdf2-sha256$1000$00$00"); false } };
        if !ok { return Err(ApiError(401, "wrong email or password".into()).into()); }
        let r = row.unwrap();
        let mut b = [0u8; 32];
        rand::thread_rng().fill_bytes(&mut b);
        let token = format!("heou_{}", hex::encode(b));
        let exp = (chrono::Utc::now() + chrono::Duration::hours(12)).to_rfc3339();
        self.db.exec("DELETE FROM user_tokens WHERE expires_at < ?1", [crate::now()])?;
        self.db.exec("INSERT INTO user_tokens (token_hash, user_id, created_at, expires_at) VALUES (?1,?2,?3,?4)", rusqlite::params![token_hash(&token), r["id"].as_i64(), crate::now(), exp])?;
        self.db.exec("UPDATE users SET last_login=?2 WHERE id=?1", rusqlite::params![r["id"].as_i64(), crate::now()])?;
        Ok(json!({"token": token, "expires_at": exp, "user": {"id": r["id"], "email": r["email"], "name": r["name"], "role": r["role"]}}))
    }

    pub fn logout(&self, token: &str) -> Result<Value> { Ok(json!({"signed_out": self.db.exec("DELETE FROM user_tokens WHERE token_hash=?1", [token_hash(token)])? > 0})) }

    /// (user id, email, role) for a valid, unexpired sign-in token.
    pub fn user_for_token(&self, token: &str) -> Option<(i64, String, String)> {
        if !token.starts_with("heou_") { return None; }
        let r = self.db.row("SELECT u.id, u.email, u.role FROM user_tokens t JOIN users u ON u.id=t.user_id WHERE t.token_hash=?1 AND t.expires_at > ?2 AND u.disabled=0", rusqlite::params![token_hash(token), crate::now()]).ok()??;
        Some((r["id"].as_i64()?, r["email"].as_str()?.to_string(), r["role"].as_str()?.to_string()))
    }

    pub fn log_activity(&self, actor: &str, method: &str, path: &str, status: u16, ip: &str) {
        let _ = self.db.exec("INSERT INTO activity (at, actor, method, path, status, ip) VALUES (?1,?2,?3,?4,?5,?6)", rusqlite::params![crate::now(), actor, method, path, status as i64, ip]);
    }

    pub fn list_activity(&self, limit: i64, actor: Option<&str>) -> Result<Value> {
        let rows = match actor {
            Some(a) => self.db.rows("SELECT * FROM activity WHERE actor=?1 ORDER BY id DESC LIMIT ?2", rusqlite::params![a, limit.clamp(1, 1000)])?,
            None => self.db.rows("SELECT * FROM activity ORDER BY id DESC LIMIT ?1", [limit.clamp(1, 1000)])?,
        };
        Ok(Value::Array(rows.into_iter().map(Value::Object).collect()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn passwords_and_roles() {
        let h = hash_password("correct horse battery");
        assert!(verify_password("correct horse battery", &h));
        assert!(!verify_password("wrong", &h));
        assert!(role_allows("viewer", "GET", "/api/sites"));
        assert!(!role_allows("viewer", "POST", "/api/crawls"));
        assert!(role_allows("editor", "POST", "/api/crawls"));
        assert!(!role_allows("editor", "POST", "/api/cms/changes/4/publish"));
        assert!(!role_allows("editor", "GET", "/api/team/users"));
        assert!(!role_allows("editor", "DELETE", "/api/sites/3"));
        assert!(!role_allows("editor", "PUT", "/api/settings"));
        assert!(!role_allows("viewer", "POST", "/mcp"));
        assert!(role_allows("admin", "POST", "/api/cms/changes/4/publish"));
    }
}
