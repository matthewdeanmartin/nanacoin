//! Market listings.
use super::*;

#[derive(Debug)]
pub(crate) struct ListingPlan {
    pub status: i64,
    pub payer: MemberId,
    pub payee: MemberId,
    pub recycle: Option<usize>,
    pub thing_index: Option<usize>,
    pub thing_recycle: Option<usize>,
    pub standard: bool,
}

pub(super) fn listing_status_tag(status: crate::domain::ListingStatus) -> i64 {
    use crate::domain::ListingStatus;
    match status {
        ListingStatus::Active => 0,
        ListingStatus::Sold => 1,
        ListingStatus::Cancelled => 2,
    }
}

pub(crate) fn listing_status(status: i64) -> crate::domain::ListingStatus {
    use crate::domain::ListingStatus;
    match status {
        0 => ListingStatus::Active,
        1 => ListingStatus::Sold,
        2 => ListingStatus::Cancelled,
        _ => unreachable!("prepared listing status"),
    }
}

// Merge bounded batches through the same COBOL comparison policy. Index
// translation is storage bookkeeping; no Rust timestamp ordering is used.
pub(super) fn oldest_record(records: &[(i64, i64)]) -> Result<Option<usize>, Error> {
    let mut winner = None;
    for (chunk, rows) in records.chunks(32).enumerate() {
        let mut frame = [0; 64];
        for index in 0..32 {
            frame[index * 2] = -1;
        }
        for (index, (timestamp, id)) in rows.iter().enumerate() {
            frame[index * 2] = *timestamp;
            frame[index * 2 + 1] = *id;
        }
        let selected = call(24, &frame)?[0];
        if selected < 0 {
            continue;
        }
        let candidate = chunk * 32 + selected as usize;
        winner = match winner {
            None => Some(candidate),
            Some(previous) => {
                for index in 0..32 {
                    frame[index * 2] = -1;
                }
                (frame[0], frame[1]) = records[previous];
                (frame[2], frame[3]) = records[candidate];
                Some(if call(24, &frame)?[0] == 0 {
                    previous
                } else {
                    candidate
                })
            }
        };
    }
    Ok(winner)
}

impl State {
    pub(crate) fn listing_plan(
        &self,
        actor: MemberId,
        command: &Command,
        now: u64,
    ) -> Result<ListingPlan, Error> {
        use crate::domain::{EconomicKind, ListingStatus, Role};
        let (action, id, title, price, details, side, economic, standard) = match command {
            Command::List {
                title,
                price,
                details,
                side,
                ..
            } => (
                0,
                None,
                Some(title),
                Some(*price),
                details.as_ref(),
                Some(*side),
                None,
                false,
            ),
            Command::ClassifiedList {
                title,
                price,
                side,
                economic,
                standard,
                ..
            } => (
                4,
                None,
                Some(title),
                Some(*price),
                None,
                Some(*side),
                Some(economic),
                *standard,
            ),
            Command::Cancel { listing } => (1, Some(*listing), None, None, None, None, None, false),
            Command::UpdateListing {
                listing,
                title,
                price,
                ..
            } => (
                2,
                Some(*listing),
                title.as_ref(),
                *price,
                None,
                None,
                None,
                false,
            ),
            Command::Buy { listing } => (3, Some(*listing), None, None, None, None, None, false),
            _ => return Err(Error::InvalidInput),
        };
        let listing = id.and_then(|id| self.listing(id).ok());
        let side = side.or_else(|| listing.map(|l| l.side));
        let economic = economic.or_else(|| listing.map(|l| &l.economic));
        let by_id = economic
            .filter(|e| e.thing != 0)
            .and_then(|e| self.things.iter().position(|t| t.id == e.thing));
        let by_name = title.and_then(|name| {
            self.things
                .iter()
                .position(|t| t.name.eq_ignore_ascii_case(name))
        });
        let same = |index: Option<usize>| {
            index.zip(economic).is_some_and(|(i, e)| {
                self.things[i].kind == e.kind && self.things[i].unit == e.unit
            })
        };
        let thing_index = by_id.or(by_name);
        let mut recycling_flags = [0; 64];
        if action == 0 || action == 4 {
            for (index, l) in self.listings.iter().enumerate() {
                recycling_flags[index] = self.listing_recyclable(l, now).into();
            }
        }
        let recycle = if self.listings.is_full() && (action == 0 || action == 4) {
            let index = call(27, &recycling_flags)?[0];
            usize::try_from(index).ok()
        } else {
            None
        };
        let mut thing_rows = [(-1, 0); 64];
        if action == 4 && self.things.is_full() {
            for (index, t) in self.things.iter().enumerate() {
                let dependencies = self
                    .listings
                    .iter()
                    .any(|l| l.economic.thing == t.id && l.status == ListingStatus::Active);
                if recyclable(1, t.standard, dependencies) {
                    thing_rows[index] = (t.updated_at as i64, t.id as i64);
                }
            }
        }
        let thing_recycle = if action == 4 && self.things.is_full() {
            oldest_record(&thing_rows)?
        } else {
            None
        };
        let kind = details.map_or(0, |d| match d.kind.as_str() {
            "" => 0,
            "item" => 1,
            "service" => 2,
            "currency" => 3,
            crate::domain::GOOD_DEED => 4,
            _ => -1,
        });
        let mut facts = [0; 39];
        facts[..30].copy_from_slice(&[
            action,
            actor.0.into(),
            self.admin(actor).is_ok().into(),
            self.member(actor)
                .is_ok_and(|m| m.role == Role::Nana)
                .into(),
            listing.is_some().into(),
            listing.map_or(0, |l| l.owner.0.into()),
            listing
                .is_some_and(|l| l.status == ListingStatus::Active)
                .into(),
            side.is_some_and(|s| s == Side::Buy).into(),
            listing.is_some_and(|l| l.is_good_deed()).into(),
            economic
                .is_some_and(|e| e.kind == EconomicKind::Labor)
                .into(),
            listing
                .map(|l| l.owner)
                .and_then(|id| self.member(id).ok())
                .is_some_and(|m| m.role == Role::Nana)
                .into(),
            price.or_else(|| listing.map(|l| l.price)).unwrap_or(0),
            title.is_some_and(|t| t.trim().is_empty()).into(),
            title.is_some().into(),
            price.is_some().into(),
            details.is_some().into(),
            kind,
            details.is_none_or(|d| d.currency.is_empty()).into(),
            details
                .is_some_and(|d| d.currency.chars().any(char::is_control))
                .into(),
            details.map_or(0, |d| d.minor_units),
            self.listings.is_full().into(),
            recycle.is_some().into(),
            economic.map_or(0, |e| e.quantity_milli.into()),
            economic.map_or(0, |e| e.thing as i64),
            by_id.is_some().into(),
            same(by_id).into(),
            by_name.is_some().into(),
            same(by_name).into(),
            self.things.is_full().into(),
            thing_recycle.is_some().into(),
        ]);
        facts[36] = thing_index.is_some_and(|i| self.things[i].standard).into();
        facts[37] = standard.into();
        facts[38] = self
            .member(actor)
            .is_ok_and(|m| m.role == Role::Nana)
            .into();
        let out = call(26, &facts)?;
        let payer = MemberId(out[31] as u8);
        let payee = MemberId(out[32] as u8);
        if action == 3 {
            self.validate_posting(
                payer,
                payee,
                listing.expect("validated listing").price,
                false,
            )?;
        }
        let thing_index = match out[33] {
            0 => by_id,
            1 => by_name,
            _ => None,
        };
        Ok(ListingPlan {
            status: out[30],
            payer,
            payee,
            recycle,
            thing_index,
            thing_recycle,
            standard: out[34] != 0,
        })
    }

    pub(crate) fn listing_view_indices(
        &self,
        wanted: Option<&str>,
    ) -> Result<heapless::Vec<usize, { crate::domain::LISTINGS }>, Error> {
        let wanted = match wanted {
            None => -1,
            Some("ACTIVE") => 0,
            Some("SOLD") => 1,
            Some("CANCELLED") => 2,
            Some(_) => 3,
        };
        // Query validation also runs for an empty book.
        policy(62, &[0, wanted, 0])?;
        let mut eligible = [false; crate::domain::LISTINGS];
        for (index, l) in self.listings.iter().enumerate() {
            let status = listing_status_tag(l.status);
            eligible[index] = call(62, &[0, wanted, status])?[16] != 0;
        }
        let mut indices = heapless::Vec::new();
        loop {
            let mut best = [-1, 0, 0];
            for (chunk, rows) in self.listings.chunks(20).enumerate() {
                let mut frame = [0; 64];
                frame[0] = 1;
                frame[1] = rows.len() as i64;
                for (local, row) in rows.iter().enumerate() {
                    frame[2 + local * 3] = ledger_number(row.created_at);
                    frame[3 + local * 3] = ledger_number(row.id);
                    frame[4 + local * 3] = eligible[chunk * 20 + local].into();
                }
                let candidate = call(62, &frame)?;
                let candidate_index = if candidate[61] < 0 {
                    -1
                } else {
                    (chunk * 20) as i64 + candidate[61]
                };
                let merged = call(
                    62,
                    &[
                        2,
                        best[0],
                        best[1],
                        best[2],
                        candidate_index,
                        candidate[62],
                        candidate[63],
                    ],
                )?;
                best.copy_from_slice(&merged[16..19]);
            }
            if best[0] < 0 {
                break;
            }
            let index = usize::try_from(best[0]).map_err(|_| Error::Unavailable)?;
            if !eligible.get(index).copied().unwrap_or(false) {
                return Err(Error::Unavailable);
            }
            eligible[index] = false;
            indices.push(index).map_err(|_| Error::Unavailable)?;
        }
        Ok(indices)
    }

    pub(crate) fn active_listing_count(&self) -> Result<usize, Error> {
        let mut count = 0;
        for listing in &self.listings {
            count = call(62, &[5, count, listing_status_tag(listing.status)])?[16];
        }
        usize::try_from(count).map_err(|_| Error::Unavailable)
    }
}
