//! What must always hold, checked by the kernel.
use super::*;

impl State {
    pub(crate) fn bank_commerce_invariants(&self) -> Result<(), Error> {
        let n = ledger_number;
        policy(
            61,
            &[
                13,
                self.commerce.requests.len() as i64,
                crate::commerce::REQUESTS as i64,
            ],
        )?;
        policy(
            61,
            &[
                13,
                self.commerce.artworks.len() as i64,
                crate::commerce::ARTWORKS as i64,
            ],
        )?;
        for (index, r) in self.commerce.requests.iter().enumerate() {
            policy(
                61,
                &[
                    14,
                    self.member(r.owner).is_ok().into(),
                    n(r.id),
                    n(self.sequence),
                    r.received,
                    r.target.is_some().into(),
                    r.target.unwrap_or(0),
                    r.title.trim().is_empty().into(),
                    self.commerce.requests[..index]
                        .iter()
                        .any(|p| p.id == r.id)
                        .into(),
                ],
            )?;
        }
        for (index, a) in self.commerce.artworks.iter().enumerate() {
            policy(
                61,
                &[
                    15,
                    self.member(a.owner).is_ok().into(),
                    self.member(a.creator).is_ok().into(),
                    n(a.id),
                    n(self.sequence),
                    n(a.revision),
                    a.price.is_some().into(),
                    a.price.unwrap_or(0),
                    art_metadata(&a.title, &a.license, &a.sha256, &a.locator)
                        .is_ok()
                        .into(),
                    self.commerce.artworks[..index]
                        .iter()
                        .any(|p| p.id == a.id)
                        .into(),
                    a.equipped.into(),
                    self.commerce.artworks[..index]
                        .iter()
                        .filter(|p| p.owner == a.owner && p.equipped)
                        .count() as i64,
                ],
            )?;
        }
        Ok(())
    }

    pub(crate) fn bank_fulfillment_invariants(&self) -> Result<(), Error> {
        use crate::fulfillment::Status;
        fn tag(status: Status) -> i64 {
            match status {
                Status::Todo => 0,
                Status::Done => 1,
                Status::Disputed => 2,
                Status::Reversed => 3,
            }
        }
        let n = ledger_number;
        policy(
            61,
            &[
                13,
                self.fulfillments.len() as i64,
                crate::fulfillment::CAPACITY as i64,
            ],
        )?;
        for (index, f) in self.fulfillments.iter().enumerate() {
            policy(
                61,
                &[
                    16,
                    n(f.payment.id),
                    n(f.transaction),
                    f.payment.to.0.into(),
                    f.provider.0.into(),
                    f.payment.from.0.into(),
                    f.recipient.0.into(),
                    f.payment.amount,
                    f.payment.usd.into(),
                    f.payment.reverses.is_some().into(),
                    self.ledger.reversed_by(f.transaction).is_some().into(),
                    (f.status == Status::Reversed).into(),
                    n(self.sequence),
                    self.member(f.provider).is_ok().into(),
                    self.member(f.recipient).is_ok().into(),
                    self.fulfillments[..index]
                        .iter()
                        .any(|p| p.transaction == f.transaction)
                        .into(),
                    f.updates.last().is_some().into(),
                    f.updates.last().map_or(-1, |u| tag(u.status)),
                    tag(f.status),
                ],
            )?;
            for u in &f.updates {
                policy(
                    61,
                    &[
                        17,
                        n(u.sequence),
                        n(self.sequence),
                        self.member(u.actor).is_ok().into(),
                    ],
                )?;
            }
        }
        Ok(())
    }

    pub(crate) fn bank_base_invariants(&self) -> Result<(), Error> {
        let n = ledger_number;
        policy(
            61,
            &[
                0,
                self.decimals.into(),
                n(self.money_epoch),
                self.ledger.epochs.len() as i64,
                self.ledger.corrections.len() as i64,
                crate::ledger::CORRECTIONS as i64,
            ],
        )?;
        for (index, l) in self.loans.iter().enumerate() {
            policy(
                61,
                &[
                    1,
                    n(l.id),
                    n(self.sequence),
                    self.loans[..index].iter().any(|p| p.id == l.id).into(),
                    l.lender.0.into(),
                    l.terms.borrower.0.into(),
                    loan_tag(l.status),
                    self.member(l.lender).is_ok().into(),
                    self.member(l.terms.borrower).is_ok().into(),
                    l.terms.amount,
                    l.terms.installment,
                    l.terms.rate_days.into(),
                    l.terms.payment_days.into(),
                    l.principal,
                    l.interest,
                    l.principal_due,
                    l.interest_due,
                    n(l.remainder),
                    n(l.accrued_at),
                    n(l.updated_at),
                    n(self.last_timestamp),
                    n(l.next_due_at),
                ],
            )?;
        }
        for q in &self.quotes {
            policy(
                61,
                &[
                    2,
                    q.nc_scale,
                    q.coins,
                    q.cents_per_coin,
                    self.decimals.into(),
                ],
            )?;
        }
        let mut sums = call(
            61,
            &[
                3,
                self.issuance_balance,
                self.lotto_escrow,
                self.usd_issuance_balance,
            ],
        )?;
        for m in &self.members {
            sums = call(61, &[4, sums[32], sums[33], m.balance, m.usd_cents])?;
        }
        policy(61, &[5, sums[32], sums[33]])
    }

    pub(crate) fn bank_ledger_invariants(&self) -> Result<(), Error> {
        use crate::ledger::{AUDIT_CACHE, CORRECTIONS};
        const BASE: i128 = 1_000_000_000_000_000;
        let n = ledger_number;
        policy(
            61,
            &[
                6,
                n(self.transactions),
                n(self.sequence),
                n(self.money_epoch),
                self.ledger.epochs.len() as i64,
                self.ledger.corrections.len() as i64,
                CORRECTIONS as i64,
                self.ledger.audit.len() as i64,
                AUDIT_CACHE as i64,
                self.history.len() as i64,
                crate::domain::HISTORY as i64,
                n(self.archive.transactions),
                n(self.archive.first_transaction),
                n(self.archive.audit_sequence),
                n(self.archive.first_page),
            ],
        )?;
        for (index, e) in self.ledger.epochs.iter().enumerate() {
            policy(
                61,
                &[
                    7,
                    index as i64,
                    e.decimals.into(),
                    e.exponent.into(),
                    self.ledger
                        .epochs
                        .get(index.wrapping_sub(1))
                        .map_or(0, |p| p.decimals.into()),
                ],
            )?;
            for (flow, value) in e.flows.iter().enumerate() {
                let high = i64::try_from(*value / BASE);
                policy(
                    61,
                    &[
                        19,
                        high.is_ok().into(),
                        high.unwrap_or(0),
                        (*value % BASE) as i64,
                        n(self.transactions),
                        flow as i64,
                    ],
                )?;
            }
        }
        policy(
            61,
            &[
                20,
                self.ledger.epochs.last().is_some().into(),
                self.ledger.epochs.last().map_or(0, |e| e.decimals.into()),
                self.decimals.into(),
            ],
        )?;
        for (index, c) in self.ledger.corrections.iter().enumerate() {
            let original = self.original_payment(c.original).ok();
            policy(
                61,
                &[
                    8,
                    n(c.original),
                    c.original_amount,
                    c.refunded,
                    c.full.is_some().into(),
                    c.full.map_or(0, n),
                    self.ledger.corrections[..index]
                        .iter()
                        .any(|p| p.original == c.original)
                        .into(),
                    original.is_some().into(),
                    original.is_some_and(|t| t.reverses.is_some()).into(),
                    original.map_or(0, |t| t.amount),
                ],
            )?;
        }
        let mut ordinal = None;
        for t in &self.history {
            policy(
                61,
                &[
                    9,
                    n(t.meta.ordinal),
                    n(self.transactions),
                    n(self.archive.first_transaction),
                    ordinal.is_some().into(),
                    ordinal.map_or(0, n),
                    n(t.meta.epoch),
                    n(self.money_epoch),
                    n(t.meta.group),
                    n(self.sequence),
                    t.meta.decimals.into(),
                    t.usd.into(),
                    self.ledger
                        .epochs
                        .get(t.meta.epoch as usize)
                        .map_or(-1, |e| e.decimals.into()),
                    t.meta.refund_units,
                    t.meta.original_amount,
                    t.reverses.is_some().into(),
                ],
            )?;
            ordinal = Some(t.meta.ordinal);
        }
        policy(
            61,
            &[
                10,
                ordinal.is_some().into(),
                ordinal.map_or(0, n),
                n(self.transactions),
                n(self.archive.first_page),
            ],
        )?;
        let mut sequence = None;
        for a in &self.ledger.audit {
            a.validate_public()?;
            policy(
                61,
                &[
                    11,
                    n(a.sequence),
                    n(self.sequence),
                    n(a.at),
                    n(self.last_timestamp),
                    sequence.is_some().into(),
                    sequence.map_or(0, n),
                ],
            )?;
            sequence = Some(a.sequence);
        }
        policy(61, &[12, n(self.sequence), sequence.map_or(0, n)])
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn flow_totals(
    totals: [i128; 20],
    amount: i64,
    from: MemberId,
    to: MemberId,
    usd: bool,
    kind: crate::domain::EconomicKind,
    quote: bool,
    lotto: bool,
    reversal: bool,
) -> Result<[i128; 20], Error> {
    use crate::domain::EconomicKind;
    let kind = match kind {
        EconomicKind::Labor => 1,
        EconomicKind::Good => 2,
        EconomicKind::LoanPrincipal => 3,
        EconomicKind::Interest => 4,
        _ => 0,
    };
    let delta = call(
        30,
        &[
            amount,
            from.0.into(),
            to.0.into(),
            usd.into(),
            quote.into(),
            lotto.into(),
            reversal.into(),
            kind,
        ],
    )?;
    let mut frame = [0; 64];
    frame[..20].copy_from_slice(&delta[8..28]);
    const BASE: i128 = 1_000_000_000_000_000;
    for (index, total) in totals.iter().enumerate() {
        frame[20 + index * 2] = i64::try_from(total / BASE).map_err(|_| Error::Overflow)?;
        frame[21 + index * 2] = (total % BASE) as i64;
    }
    let out = call(31, &frame)?;
    let mut result = [0; 20];
    for (index, total) in result.iter_mut().enumerate() {
        *total = i128::from(out[20 + index * 2]) * BASE + i128::from(out[21 + index * 2]);
    }
    Ok(result)
}

pub(super) fn physical_kind(kind: crate::domain::EconomicKind) -> i64 {
    match kind {
        crate::domain::EconomicKind::Labor => 1,
        crate::domain::EconomicKind::Good => 2,
        _ => 0,
    }
}
