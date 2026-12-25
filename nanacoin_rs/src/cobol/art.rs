//! Art and gifts.
use super::*;

#[derive(Debug)]
pub(crate) struct ArtPlan {
    pub owner: MemberId,
    pub price: Option<i64>,
    pub equipped: bool,
    pub revision: u64,
    pub seller: MemberId,
    pub amount: i64,
    pub clear_equipment: u64,
}

#[derive(Debug)]
pub(crate) struct GiftPlan {
    pub received: i64,
    pub closed: bool,
    pub owner: MemberId,
}

pub(crate) fn art_metadata(title: &str, license: &str, hash: &str, url: &str) -> Result<(), Error> {
    let mut frame = [0; 64];
    frame[0] = title.trim().is_empty().into();
    frame[1] = license.trim().is_empty().into();
    frame[2] = hash.len() as i64;
    frame[3] = url.len() as i64;
    let mut bytes = [0; 256];
    let hash_len = hash.len().min(64);
    let url_len = url.len().min(192);
    bytes[..hash_len].copy_from_slice(&hash.as_bytes()[..hash_len]);
    bytes[64..64 + url_len].copy_from_slice(&url.as_bytes()[..url_len]);
    for (index, bytes) in bytes.chunks_exact(8).enumerate() {
        frame[4 + index] = i64::from_ne_bytes(bytes.try_into().unwrap());
    }
    call(59, &frame).map(|_| ())
}

impl State {
    pub(crate) fn art_plan(
        &self,
        actor: MemberId,
        action: &crate::commerce::Action,
        sequence: u64,
    ) -> Result<ArtPlan, Error> {
        use crate::commerce::Action;
        let mut frame = [0; 64];
        frame[1] = actor.0.into();
        frame[2] = self.member(actor)?.disabled.into();
        frame[3] = (self.commerce.artworks.len() >= crate::commerce::ARTWORKS).into();
        frame[18] = sequence as i64;
        let id = match action {
            Action::MintArt {
                title,
                license,
                sha256,
                locator,
            } => {
                frame[17] = match art_metadata(title, license, sha256, locator) {
                    Ok(()) => 1,
                    Err(Error::InvalidInput) => 0,
                    Err(error) => return Err(error),
                };
                None
            }
            Action::ListArt { art, price } => {
                frame[0] = 1;
                frame[19] = price.is_some().into();
                frame[20] = price.unwrap_or(0);
                Some(*art)
            }
            Action::BuyArt {
                art,
                expected_owner,
                expected_revision,
                expected_price,
            } => {
                frame[0] = 2;
                frame[10] = expected_owner.0.into();
                frame[11] = (*expected_revision).min(i64::MAX as u64) as i64;
                frame[12] = *expected_price;
                Some(*art)
            }
            Action::GiftArt { art, to } => {
                frame[0] = 3;
                frame[13] = to.0.into();
                let recipient = self.member(*to).ok();
                frame[14] = recipient.is_some().into();
                frame[15] = recipient.is_some_and(|m| m.disabled).into();
                Some(*art)
            }
            Action::EquipArt { art, equipped } => {
                frame[0] = 4;
                frame[16] = (*equipped).into();
                Some(*art)
            }
            _ => unreachable!("art command"),
        };
        if let Some(art) = id.and_then(|id| self.artwork(id).ok()) {
            frame[4] = 1;
            frame[5] = art.owner.0.into();
            frame[6] = art.price.is_some().into();
            frame[7] = art.price.unwrap_or(0);
            frame[8] = art.equipped.into();
            frame[9] = art.revision as i64;
        }
        let out = call(58, &frame)?;
        let mut plan = ArtPlan {
            owner: MemberId(out[30] as u8),
            price: (out[31] == 1).then_some(out[32]),
            equipped: out[33] == 1,
            revision: out[34] as u64,
            seller: MemberId(out[35] as u8),
            amount: out[36],
            clear_equipment: 0,
        };
        if matches!(action, Action::BuyArt { .. }) {
            self.validate_posting(actor, plan.seller, plan.amount, false)?;
        }
        if out[37] == 1 {
            for (chunk, rows) in self.commerce.artworks.chunks(32).enumerate() {
                let mut input = [0; 64];
                input[0] = actor.0.into();
                input[1] = rows.len() as i64;
                for (index, art) in rows.iter().enumerate() {
                    input[index + 2] = art.owner.0.into();
                }
                plan.clear_equipment |= (call(60, &input)?[63] as u64) << (chunk * 32);
            }
        }
        Ok(plan)
    }

    pub(crate) fn gift_plan(
        &self,
        actor: MemberId,
        action: &crate::commerce::Action,
        now: u64,
    ) -> Result<GiftPlan, Error> {
        use crate::commerce::Action;
        let mut frame = [0; 64];
        frame[1] = actor.0.into();
        frame[2] = self.member(actor)?.disabled.into();
        frame[3] = now.min(i64::MAX as u64) as i64;
        frame[4] = (self.commerce.requests.len() >= crate::commerce::REQUESTS).into();
        match action {
            Action::CreateRequest {
                title,
                target,
                deadline,
                ..
            } => {
                frame[8] = deadline.is_some().into();
                frame[9] = deadline.map_or(0, |v| v.min(i64::MAX as u64) as i64);
                frame[10] = target.is_some().into();
                frame[11] = target.unwrap_or(0);
                frame[12] = title.trim().is_empty().into();
            }
            Action::CloseRequest { request } | Action::Contribute { request, .. } => {
                frame[0] = if matches!(action, Action::CloseRequest { .. }) {
                    1
                } else {
                    2
                };
                if let Ok(r) = self.gift_request(*request) {
                    frame[5] = 1;
                    frame[6] = r.owner.0.into();
                    frame[7] = r.closed.into();
                    frame[8] = r.deadline.is_some().into();
                    frame[9] = r.deadline.unwrap_or(0) as i64;
                    frame[13] = r.received;
                }
                if let Action::Contribute { amount, .. } = action {
                    frame[14] = *amount;
                }
            }
            _ => unreachable!("gift command"),
        }
        let out = call(55, &frame)?;
        let owner = MemberId(out[23] as u8);
        if let Action::Contribute { amount, .. } = action {
            self.validate_posting(actor, owner, *amount, false)?;
            if out[21] != 0 {
                return Err(Error::Overflow);
            }
        }
        Ok(GiftPlan {
            received: out[20],
            closed: out[22] == 1,
            owner,
        })
    }
}
