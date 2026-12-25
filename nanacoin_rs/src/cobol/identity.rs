//! Members, roles and login.
use super::*;

// Transient publication plan: never serialized and never independently durable.
// Every event has at most two cash legs (FX or principal plus interest).
#[derive(Debug)]
pub(crate) struct IdentityPlan {
    pub id: MemberId,
    pub role: crate::domain::Role,
    pub kind: crate::domain::MemberKind,
    pub disabled: bool,
    pub revoke_keys: bool,
    pub key_created: u64,
    pub full_key: bool,
    pub default_household: bool,
    pub settlement: u64,
    pub grant: bool,
}

pub(crate) fn identity_query(values: &[i64]) -> Result<[i64; 64], Error> {
    call(9, values)
}

impl State {
    pub(crate) fn identity_policy(&self, actor: MemberId, command: &Command) -> Result<(), Error> {
        use crate::domain::Role;
        match command {
            Command::UpdateMember {
                member,
                display_name,
                password,
                role,
                disabled,
                mastodon_id,
                bio,
            } => {
                let target = self.members.iter().find(|m| m.id == *member);
                let text = mastodon_id.as_ref().map_or("", |m| m.as_str());
                let empty = text.is_empty();
                let text = text.strip_prefix('@').unwrap_or(text);
                let mut parts = text.split('@');
                let user = parts.next().unwrap_or_default();
                let host = parts.next().unwrap_or_default();
                policy(
                    17,
                    &[
                        target.is_some().into(),
                        bio.as_ref()
                            .is_some_and(|b| b.chars().any(char::is_control))
                            .into(),
                        target.is_some_and(|m| m.password.is_some()).into(),
                        password.is_some().into(),
                        (actor == *member).into(),
                        role.is_some().into(),
                        disabled.is_some().into(),
                        self.admin(actor).is_ok().into(),
                        display_name
                            .as_ref()
                            .is_some_and(|n| n.trim().is_empty())
                            .into(),
                        display_name
                            .as_ref()
                            .is_some_and(|n| n.chars().any(char::is_control))
                            .into(),
                        empty.into(),
                        user.is_empty().into(),
                        host.is_empty().into(),
                        parts.next().is_some().into(),
                        host.contains('.').into(),
                        text.chars()
                            .any(|c| c.is_control() || c.is_whitespace() || c == '/')
                            .into(),
                        password.as_ref().is_none_or(|p| p.valid()).into(),
                        target.is_some_and(|m| m.role == Role::Nana).into(),
                        target.is_some_and(|m| m.disabled).into(),
                        (*role == Some(Role::User) || *disabled == Some(true)).into(),
                        self.active_nana_count()?,
                    ],
                )
            }
            Command::MigrateMember {
                member,
                username,
                password,
            } => {
                let target = self.members.iter().find(|m| m.id == *member);
                policy(
                    23,
                    &[
                        0,
                        self.admin(actor).is_ok().into(),
                        (actor == *member).into(),
                        target.is_some().into(),
                        target.is_some_and(|m| m.password.is_some()).into(),
                        username.trim().is_empty().into(),
                        username.chars().any(char::is_control).into(),
                        password.valid().into(),
                        self.members.len() as i64,
                        self.members.capacity() as i64,
                        self.members.iter().any(|m| m.username == *username).into(),
                        0,
                    ],
                )
            }
            Command::AddMember { name, token_hash } => policy(
                23,
                &[
                    1,
                    self.admin(actor).is_ok().into(),
                    0,
                    0,
                    0,
                    name.trim().is_empty().into(),
                    name.chars().any(char::is_control).into(),
                    0,
                    self.members.len() as i64,
                    self.members.capacity() as i64,
                    self.members
                        .iter()
                        .any(|m| m.name == *name || m.token_hash == *token_hash)
                        .into(),
                    (*token_hash == [0; 32]).into(),
                ],
            ),
            _ => Err(Error::InvalidInput),
        }
    }

    pub(super) fn active_nana_count(&self) -> Result<i64, Error> {
        let mut count = 0;
        for rows in self.members.chunks(30) {
            let mut frame = [0; 64];
            frame[0] = 6;
            frame[1] = count;
            frame[2] = rows.len() as i64;
            for (index, m) in rows.iter().enumerate() {
                frame[3 + index * 2] = (m.role == crate::domain::Role::Nana).into();
                frame[4 + index * 2] = m.disabled.into();
            }
            count = identity_query(&frame)?[16];
        }
        Ok(count)
    }

    pub(super) fn identity_plan(&self, event: &Event) -> Result<Option<IdentityPlan>, Error> {
        use crate::domain::{MemberKind, Role};
        use crate::offers::DEFAULT_SETTLEMENT;
        let mut f = [0; 16];
        f[1] = self.members.len() as i64;
        f[10] = event.timestamp as i64;
        f[11] = self.household_name.is_empty().into();
        f[12] = self.offer_settles_after as i64;
        f[13] = -1;
        f[14] = DEFAULT_SETTLEMENT as i64;
        match &event.command {
            Command::Provision { .. } => f[0] = 0,
            Command::CreateMember { role, grant, .. } => {
                f[0] = 1;
                f[2] = (*role == Role::Nana).into();
                f[15] = *grant;
            }
            Command::CreateBot { grant, .. } => {
                f[0] = 2;
                f[15] = *grant;
            }
            Command::AddMember { .. } => f[0] = 3,
            Command::UpdateMember {
                member,
                password,
                role,
                disabled,
                ..
            } => {
                f[0] = 4;
                let target = self.member(*member)?;
                f[2] = (*role == Some(Role::Nana)).into();
                f[3] = (target.role == Role::Nana).into();
                f[4] = target.disabled.into();
                f[5] = role.is_some().into();
                f[6] = disabled.is_some().into();
                f[7] = (*disabled == Some(true)).into();
                f[8] = password.is_some().into();
            }
            Command::SetApiKey { key_hash, .. } => {
                f[0] = 5;
                f[9] = (*key_hash == [0; 32]).into();
            }
            Command::SetReadKey { key_hash, .. } => {
                f[0] = 6;
                f[9] = (*key_hash == [0; 32]).into();
            }
            Command::MigrateMember { .. } => f[0] = 7,
            Command::Configure {
                offer_settles_after,
                ..
            } => {
                f[0] = 8;
                f[13] = offer_settles_after.map_or(-1, |s| s as i64);
            }
            _ => return Ok(None),
        }
        let out = call(29, &f)?;
        Ok(Some(IdentityPlan {
            id: MemberId(out[32] as u8),
            role: if out[33] == 1 { Role::Nana } else { Role::User },
            kind: if out[34] == 1 {
                MemberKind::Bot
            } else {
                MemberKind::Human
            },
            disabled: out[35] != 0,
            revoke_keys: out[36] != 0,
            key_created: out[37] as u64,
            full_key: out[38] != 0,
            default_household: out[39] != 0,
            settlement: out[40] as u64,
            grant: out[41] != 0,
        }))
    }
}

pub(crate) fn member_wire(
    blank: bool,
    bot: bool,
    nana: bool,
    grant: bool,
    initial: i64,
) -> Result<(bool, i64), Error> {
    let out = call(
        49,
        &[
            2,
            blank.into(),
            bot.into(),
            nana.into(),
            grant.into(),
            initial,
        ],
    )?;
    Ok((out[7] != 0, out[8]))
}
