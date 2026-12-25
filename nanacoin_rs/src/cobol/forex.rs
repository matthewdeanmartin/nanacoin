//! Currency quotes.
use super::*;

#[derive(Debug)]
pub(crate) struct QuotePlan {
    pub status: crate::forex::QuoteStatus,
    pub seller: MemberId,
    pub buyer: MemberId,
    pub cents: i64,
    pub recycle: Option<usize>,
}

pub(super) fn quote_side(side: crate::forex::QuoteSide) -> i64 {
    match side {
        crate::forex::QuoteSide::ASK => 0,
        crate::forex::QuoteSide::BID => 1,
    }
}

pub(super) fn quote_status(status: crate::forex::QuoteStatus) -> i64 {
    match status {
        crate::forex::QuoteStatus::Open => 0,
        crate::forex::QuoteStatus::Filled => 1,
        crate::forex::QuoteStatus::Cancelled => 2,
    }
}

pub(crate) fn quote_projection(q: &crate::forex::Quote, now: u64, taker: MemberId) -> [i64; 64] {
    call(
        50,
        &[
            quote_status(q.status),
            now.min(i64::MAX as u64) as i64,
            q.expires_at as i64,
            quote_side(q.side),
            q.maker.0.into(),
            taker.0.into(),
        ],
    )
    .expect("initialized quote projection")
}

pub(crate) fn quote_view_status(q: &crate::forex::Quote, now: u64) -> &'static str {
    match quote_projection(q, now, MemberId(0))[7] {
        0 => "OPEN",
        1 => "FILLED",
        2 => "CANCELLED",
        3 => "EXPIRED",
        _ => unreachable!("projected quote status"),
    }
}

pub(crate) fn quote_order(state: &State) -> Result<heapless::Vec<&crate::forex::Quote, 16>, Error> {
    let mut frame = [0; 64];
    for index in 0..16 {
        frame[index * 3] = -1;
    }
    for (index, q) in state.quotes.iter().enumerate() {
        frame[index * 3] = quote_side(q.side);
        frame[index * 3 + 1] = q.cents_per_coin;
        frame[index * 3 + 2] = q.id as i64;
    }
    let out = call(52, &frame)?;
    let mut rows = heapless::Vec::new();
    for index in &out[48..48 + state.quotes.len()] {
        rows.push(
            state
                .quotes
                .get(*index as usize)
                .ok_or(Error::Unavailable)?,
        )
        .map_err(|_| Error::Capacity)?;
    }
    Ok(rows)
}

impl State {
    pub(crate) fn quote_plan(
        &self,
        actor: MemberId,
        c: &Command,
        now: u64,
    ) -> Result<QuotePlan, Error> {
        let mut frame = [0; 64];
        frame[1] = actor.0.into();
        frame[2] = (self.member(actor)?.role == crate::domain::Role::Nana).into();
        frame[3] = now.min(i64::MAX as u64) as i64;
        match c {
            Command::PostQuote {
                side,
                cents_per_coin,
                coins,
                expires_at,
            } => {
                frame[6] = quote_side(*side);
                frame[9] = *cents_per_coin;
                frame[10] = *coins;
                frame[11] = crate::money::scale(self.decimals);
                frame[12] = (*expires_at).min(i64::MAX as u64) as i64;
            }
            Command::TakeQuote { quote } | Command::CancelQuote { quote } => {
                frame[0] = if matches!(c, Command::TakeQuote { .. }) {
                    1
                } else {
                    2
                };
                if let Ok(q) = self.quote(*quote) {
                    frame[4] = 1;
                    frame[5] = q.maker.0.into();
                    frame[6] = quote_side(q.side);
                    frame[7] = quote_status(q.status);
                    frame[8] = q.live(now).into();
                    frame[9] = q.cents_per_coin;
                    frame[10] = q.coins;
                    frame[11] = q.nc_scale;
                }
            }
            _ => unreachable!("quote command"),
        }
        for (index, q) in self.quotes.iter().enumerate() {
            frame[26 + index * 2] = q.maker.0.into();
            frame[27 + index * 2] = q.live(now).into();
        }
        let out = call(51, &frame)?;
        let plan = QuotePlan {
            status: match out[16] {
                0 => crate::forex::QuoteStatus::Open,
                1 => crate::forex::QuoteStatus::Filled,
                2 => crate::forex::QuoteStatus::Cancelled,
                _ => return Err(Error::Unavailable),
            },
            seller: MemberId(out[17] as u8),
            buyer: MemberId(out[18] as u8),
            cents: out[19],
            recycle: if matches!(c, Command::PostQuote { .. }) && self.quotes.is_full() {
                let mut rows = heapless::Vec::<(i64, i64), 16>::new();
                for q in &self.quotes {
                    rows.push((
                        if q.live(now) { -1 } else { q.updated_at as i64 },
                        q.id as i64,
                    ))
                    .unwrap();
                }
                Some(oldest_record(&rows)?.ok_or(Error::Capacity)?)
            } else {
                None
            },
        };
        if matches!(c, Command::TakeQuote { .. }) {
            self.validate_currency_posting(plan.seller, plan.buyer, frame[10], false, false)?;
            self.validate_currency_posting(plan.buyer, plan.seller, plan.cents, false, true)?;
        }
        Ok(plan)
    }
}

pub(crate) fn exchange_cents(coins: i64, rate: i64, scale: i64) -> Result<i64, Error> {
    call(3, &[coins, rate, scale]).map(|out| out[3])
}
