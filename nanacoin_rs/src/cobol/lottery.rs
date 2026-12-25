//! The lotto.
use super::*;

#[derive(Clone, Copy, Debug)]
pub(crate) struct LottoPlan {
    pub amount: i64,
    pub pool: i64,
    pub escrow: i64,
    pub interest: i64,
    pub interest_remaining: i64,
    pub winner: Option<MemberId>,
    pub step: u8,
    pub from: MemberId,
    pub to: MemberId,
    pub kind: crate::domain::EconomicKind,
    pub tickets: u32,
    pub index: Option<usize>,
    pub recycle: Option<usize>,
}

pub(super) fn lotto_kind(kind: crate::lotto::LottoKind) -> i64 {
    match kind {
        crate::lotto::LottoKind::Simple => 0,
        crate::lotto::LottoKind::Delayed => 1,
        crate::lotto::LottoKind::Savings => 2,
    }
}

pub(crate) fn lotto_projection(l: &crate::lotto::Lotto, now: u64) -> [i64; 64] {
    let mut frame = [0; 36];
    frame[..4].copy_from_slice(&[
        lotto_kind(l.terms.kind),
        l.terms.closes_at as i64,
        l.step.into(),
        i64::try_from(now).unwrap_or(i64::MAX),
    ]);
    for (out, count) in frame[4..].iter_mut().zip(l.tickets) {
        *out = count.into();
    }
    call(33, &frame).expect("bounded lotto projection")
}

impl State {
    pub(crate) fn lotto_plan(
        &self,
        actor: MemberId,
        command: &Command,
        now: u64,
    ) -> Result<LottoPlan, Error> {
        let (action, terms, row_id, input, expected) = match command {
            Command::CreateLotto { terms } => (1, Some(terms), None, 0, 0),
            Command::BuyTickets { lotto, count } => (2, None, Some(*lotto), i64::from(*count), 0),
            Command::RunLotto {
                lotto,
                ticket,
                step,
            } => (
                3,
                None,
                Some(*lotto),
                i64::try_from(*ticket).unwrap_or(i64::MAX),
                i64::from(*step),
            ),
            _ => return Err(Error::InvalidInput),
        };
        let index = row_id.and_then(|id| self.lottos.iter().position(|l| l.id == id));
        let row = index.map(|i| &self.lottos[i]);
        let terms = terms.or_else(|| row.map(|l| &l.terms));
        let mut book = [0; 17];
        book[0] = self.lottos.len() as i64;
        for (out, l) in book[1..].iter_mut().zip(&self.lottos) {
            *out = l.step.into();
        }
        let first = call(34, &book)?[17];
        let recycle = (first > 0).then(|| first as usize - 1);
        let member = self.member(actor).ok();
        let mut frame = [0; 56];
        frame[..23].copy_from_slice(&[
            action,
            i64::try_from(now).unwrap_or(i64::MAX),
            actor.0.into(),
            self.admin(actor).is_ok().into(),
            row.is_some().into(),
            terms.map_or(0, |t| lotto_kind(t.kind)),
            terms
                .is_some_and(|t| {
                    !t.title.trim().is_empty() && !t.title.chars().any(char::is_control)
                })
                .into(),
            terms.map_or(0, |t| t.ticket_price),
            terms.map_or(0, |t| i64::try_from(t.closes_at).unwrap_or(i64::MAX)),
            terms.map_or(0, |t| t.rate_bps.into()),
            row.map_or(0, |l| l.house.0.into()),
            row.map_or(0, |l| l.step.into()),
            row.map_or(0, |l| l.pool),
            row.map_or(0, |l| l.escrow),
            row.map_or(0, |l| l.interest),
            row.map_or(0, |l| l.interest_remaining),
            row.and_then(|l| l.winner).map_or(0, |id| id.0.into()),
            input,
            self.lotto_escrow,
            if action == 3 {
                row.and_then(|l| self.member(l.house).ok())
                    .map_or(0, |m| m.balance)
            } else {
                member.map_or(0, |m| m.balance)
            },
            expected,
            self.lottos.len() as i64,
            first,
        ]);
        if let Some(l) = row {
            for (out, n) in frame[24..].iter_mut().zip(l.tickets) {
                *out = n.into();
            }
        }
        let out = call(32, &frame)?;
        let parties = out[63] & 65535;
        let p = LottoPlan {
            amount: out[56],
            pool: out[57],
            escrow: out[58],
            interest: out[59],
            interest_remaining: out[60],
            winner: (out[61] != 0).then(|| MemberId(out[61] as u8)),
            step: out[62] as u8,
            from: MemberId((parties / 256) as u8),
            to: MemberId((parties % 256) as u8),
            kind: if out[63] & 65536 != 0 {
                crate::domain::EconomicKind::Interest
            } else {
                crate::domain::EconomicKind::Other
            },
            tickets: out[23] as u32,
            index,
            recycle,
        };
        if p.amount > 0 && action == 3 {
            let target = self.member(p.to)?.balance;
            call(
                1,
                &[
                    self.bank_balance(p.from, false),
                    target,
                    p.amount,
                    (p.from == MemberId(0)).into(),
                    1,
                    0,
                    0,
                    0,
                    1,
                    (p.from == p.to).into(),
                    p.from.0.into(),
                    p.to.0.into(),
                    0,
                    self.credit_blocked.into(),
                ],
            )?;
        }
        Ok(p)
    }
}

pub(crate) fn lotto_winner(l: &crate::lotto::Lotto, ticket: u64) -> Option<MemberId> {
    let mut frame = lotto_projection(l, 0);
    frame[41] = i64::try_from(ticket).unwrap_or(i64::MAX);
    let winner = call(33, &frame).expect("bounded ticket selection")[42];
    (winner != 0).then_some(MemberId(winner as u8))
}

impl State {
    pub(crate) fn lotto_invariants(&self) -> Result<(), Error> {
        let mut escrow = 0;
        let mut present = 0i64;
        for index in 0..crate::domain::MEMBERS {
            if self.member(MemberId(index as u8 + 1)).is_ok() {
                present |= 1 << index;
            }
        }
        for (index, l) in self.lottos.iter().enumerate() {
            let mut frame = [0; 48];
            frame[..16].copy_from_slice(&[
                l.id as i64,
                self.sequence as i64,
                self.lottos[..index]
                    .iter()
                    .any(|other| other.id == l.id)
                    .into(),
                self.member(l.house).is_ok().into(),
                lotto_kind(l.terms.kind),
                l.terms.ticket_price,
                l.terms.rate_bps.into(),
                l.terms.closes_at as i64,
                l.step.into(),
                l.pool,
                l.escrow,
                l.interest,
                l.interest_remaining,
                l.winner
                    .map_or(0, |w| if w.0 == 0 { -1 } else { w.0.into() }),
                present,
                escrow,
            ]);
            for (out, count) in frame[16..].iter_mut().zip(l.tickets) {
                *out = count.into();
            }
            escrow = call(35, &frame).map_err(|_| Error::CorruptJournal)?[48];
        }
        let mut final_frame = [0; 51];
        final_frame[15] = escrow;
        final_frame[49] = self.lotto_escrow;
        final_frame[50] = 1;
        call(35, &final_frame).map_err(|_| Error::CorruptJournal)?;
        Ok(())
    }
}
