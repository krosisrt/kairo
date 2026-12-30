//! The hosts of the separate Skein app into this store (docs/one-app/PLAN.md §10, the import).
//!
//! It only adds. A host is the same one when it has the same id, or when both stores know its name
//! from the ssh config; such a host keeps everything it has here, and gets from Skein only what is
//! empty. `from_skein` remembers what was taken, so a second import does not undo what was changed
//! or cleared here since.

use super::{err, Connection, LinkState, Owner, Store};
use crate::import::Part;
use rusqlite::params;
use std::collections::HashSet;

#[derive(Debug, Default)]
pub struct TakenHosts {
    pub part: Part,
    /// The names left out: what else is filed under them (settings, tunnels) is another host's here.
    pub left: HashSet<String>,
    /// Kairo's own hosts that have another address here than in Skein: Skein's passwords are not for them.
    pub elsewhere: HashSet<String>,
}

impl Store {
    /// Every connection that has a credential for `role`, by name, with what it is.
    pub fn credentials(&self, role: &str) -> Result<Vec<(String, String)>, String> {
        let mut st = self
            .db
            .prepare("SELECT c.name, k.keychain_name FROM credential k JOIN connection c ON c.id = k.connection_id WHERE k.role = ?1 ORDER BY c.name")
            .map_err(err)?;
        let rows = st.query_map([role], |r| Ok((r.get(0)?, r.get(1)?))).map_err(err)?;
        rows.collect::<Result<_, _>>().map_err(err)
    }

    /// Adds `other`'s hosts and folders, all or nothing. The config is synced into this store
    /// first (`sync::sync`), so its hosts are known here.
    pub fn take_from(&self, other: &Store) -> Result<TakenHosts, String> {
        let (mine, theirs) = (self.folders()?, other.folders()?);
        let mut out = TakenHosts::default();
        let tx = self.db.unchecked_transaction().map_err(err)?;
        tx.execute_batch("CREATE TABLE IF NOT EXISTS from_skein (id TEXT PRIMARY KEY)").map_err(err)?;
        for name in &theirs.own {
            self.add_folder(name)?;
        }
        for (heading, folder) in &theirs.headings {
            tx.execute("INSERT OR IGNORE INTO heading_folder (heading, folder) VALUES (?1, ?2)", params![heading, folder]).map_err(err)?;
        }
        for c in other.list()? {
            if !crate::connect::KINDS.contains(&c.kind.as_str()) {
                out.leave(&c.name, &format!("Kairo does not know its kind, {}", c.kind));
                continue;
            }
            let folder = theirs.of(&c, c.folder.as_deref());
            let of_config = |c: &Connection| c.kind == "ssh" && c.owner != Owner::Skein;
            let here = match self.get(&c.id)? {
                Some(h) => Some(h),
                None => match self.by_name(&c.name)? {
                    Some(h) if of_config(&h) && of_config(&c) => Some(h),
                    Some(_) => {
                        out.leave(&c.name, "another host has that name in Kairo");
                        continue;
                    }
                    None => None,
                },
            };
            let id = match &here {
                Some(h) => {
                    out.part.same += 1;
                    if h.name != c.name {
                        // Renamed since: Skein's settings are under a name it no longer has.
                        out.left.insert(c.name.clone());
                    }
                    h.id.clone()
                }
                None => {
                    if let Err(e) = super::check_name(&c.name) {
                        out.leave(&c.name, &e);
                        continue;
                    }
                    self.add_as_own(&c, folder.as_deref())?;
                    out.part.added += 1;
                    c.id.clone()
                }
            };
            // A block of the ssh config is the same for both; what Skein has of it may be old.
            let elsewhere = here.as_ref().is_some_and(|h| h.owner == Owner::Skein && (h.kind != c.kind || if crate::connect::own_params(&c.kind) { h.params != c.params } else { h.ssh.normalized() != c.ssh.normalized() }));
            let first = tx.execute("INSERT OR IGNORE INTO from_skein (id) VALUES (?1)", [&c.id]).map_err(err)? == 1;
            if elsewhere {
                out.elsewhere.insert(c.name.clone());
                if first && other.credential(&c.id, "password")?.is_some() {
                    out.part.left.push(format!("{}: its password, as its address is another in Kairo", c.name));
                }
            }
            if let Some(h) = here.filter(|_| first) {
                tx.execute(
                    "UPDATE connection SET title = coalesce(title, ?2), icon = coalesce(icon, ?3), icon_color = coalesce(icon_color, ?4),
                     text_color = coalesce(text_color, ?5), notes = coalesce(notes, ?6) WHERE id = ?1",
                    params![id, c.title, c.icon, c.icon_color, c.text_color, c.notes],
                )
                .map_err(err)?;
                let moved = theirs.moved.contains_key(&c.id) || c.owner == Owner::Written;
                if moved && !mine.moved.contains_key(&id) && mine.of(&h, h.folder.as_deref()) != folder {
                    tx.execute("INSERT INTO moved (connection_id, folder) VALUES (?1, ?2)", params![id, folder]).map_err(err)?;
                }
            }
            if first && !elsewhere {
                for role in ["password", "cert_pin"] {
                    if let Some(v) = other.credential(&c.id, role)? {
                        tx.execute("INSERT OR IGNORE INTO credential (connection_id, role, keychain_name) VALUES (?1, ?2, ?3)", params![id, role, v]).map_err(err)?;
                    }
                }
            }
        }
        tx.commit().map_err(err)?;
        Ok(out)
    }

    /// A host with no block in this computer's ssh config is Kairo's own, whoever owned it there.
    fn add_as_own(&self, c: &Connection, folder: Option<&str>) -> Result<(), String> {
        let own = crate::connect::own_params(&c.kind);
        let fields = if own { serde_json::to_string(&c.params) } else { serde_json::to_string(&c.ssh.normalized()) }.map_err(err)?;
        self.db
            .execute(
                "INSERT INTO connection (id, name, kind, folder, title, icon, icon_color, text_color, notes, open_as, params, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                params![c.id, c.name, c.kind, folder, c.title, c.icon, c.icon_color, c.text_color, c.notes, c.open_as, fields, c.created_at, c.updated_at],
            )
            .map_err(err)?;
        self.takes_name(&c.name)?;
        if c.kind == "ssh" {
            self.db
                .execute(
                    "INSERT INTO ssh_link (connection_id, owner, state) VALUES (?1, ?2, ?3)",
                    params![c.id, Owner::Skein.as_str(), LinkState::InStep.as_str()],
                )
                .map_err(err)?;
        }
        Ok(())
    }
}

impl TakenHosts {
    fn leave(&mut self, name: &str, why: &str) {
        self.part.left.push(format!("{name}: {why}"));
        self.left.insert(name.to_string());
    }
}
