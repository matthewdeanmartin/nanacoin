//! Currency reform and corrections.
use super::*;

#[derive(Clone, Copy, Debug)]
pub(crate) struct ReformPlan {
    pub exponent: i16,
    pub next_epoch: u64,
    pub nc_scale: i64,
}

pub(crate) fn reform_fraction(
    interest: i64,
    remainder: u64,
    denominator: u64,
    exponent: i16,
    principal: i64,
) -> Result<(i64, u64), Error> {
    let out = call(
        7,
        &[
            interest,
            remainder as i64,
            denominator as i64,
            exponent.into(),
            principal,
        ],
    )?;
    Ok((out[5], out[6] as u64))
}

impl State {
    pub(crate) fn reform_policy(
        &self,
        decimals: u8,
        power: i8,
        expected_epoch: u64,
        expected_sequence: u64,
    ) -> Result<ReformPlan, Error> {
        let out = call(
            36,
            &[
                decimals.into(),
                power.into(),
                self.decimals.into(),
                self.ledger.epochs.len() as i64,
                self.money_epoch as i64,
                self.sequence as i64,
                expected_epoch as i64,
                expected_sequence as i64,
                crate::ledger::EPOCHS as i64,
            ],
        )?;
        Ok(ReformPlan {
            exponent: out[9] as i16,
            next_epoch: out[10] as u64,
            nc_scale: out[11],
        })
    }

    pub(crate) fn reform_field(
        &self,
        value: i64,
        decimals: u8,
        power: i8,
        kind: i64,
    ) -> Result<i64, Error> {
        Ok(call(
            38,
            &[
                value,
                self.decimals.into(),
                decimals.into(),
                power.into(),
                kind,
            ],
        )?[5])
    }
}

pub(crate) fn reform_lotto_consistency(pool: i64, interest: i64, rate: u32) -> Result<(), Error> {
    policy(37, &[pool, interest, rate.into()])
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct CorrectionPolicy {
    pub payer: MemberId,
    pub payee: MemberId,
    pub units: i64,
    pub overdraft: bool,
}

impl State {
    pub(crate) fn account_posting(
        &self,
        from: MemberId,
        to: MemberId,
        amount: i64,
        correction: bool,
        usd: bool,
    ) -> Result<(), Error> {
        let source = self.member(from).ok();
        let target = self.member(to).ok();
        call(
            39,
            &[
                from.0.into(),
                to.0.into(),
                amount,
                correction.into(),
                usd.into(),
                source.is_some().into(),
                source.is_some_and(|m| m.disabled).into(),
                target.is_some().into(),
                target.is_some_and(|m| m.disabled).into(),
                self.bank_balance(from, usd),
                self.bank_balance(to, usd),
            ],
        )
        .map(|_| ())
    }

    pub(crate) fn correction_policy(
        &self,
        actor: MemberId,
        id: u64,
        units: Option<i64>,
    ) -> Result<CorrectionPolicy, Error> {
        let tx = self.original_payment(id).ok();
        let out = call(
            41,
            &[
                if units.is_some() { 0 } else { 1 },
                tx.is_some().into(),
                actor.0.into(),
                self.member(actor)
                    .is_ok_and(|m| m.role == crate::domain::Role::Nana && !m.disabled)
                    .into(),
                tx.map_or(0, |t| t.from.0.into()),
                tx.map_or(0, |t| t.to.0.into()),
                tx.map_or(0, |t| t.amount),
                tx.is_some_and(|t| t.reverses.is_some()).into(),
                tx.is_some_and(|t| t.usd).into(),
                tx.is_some_and(|t| t.loan.is_some()).into(),
                tx.is_some_and(|t| t.lotto.is_some()).into(),
                tx.is_some_and(|t| t.quote.is_some()).into(),
                tx.is_some_and(|t| t.meta.art.is_some()).into(),
                self.ledger.refunded(id),
                self.ledger.reversed_by(id).is_some().into(),
                units.unwrap_or(0),
                self.ledger.corrections.len() as i64,
                crate::ledger::CORRECTIONS as i64,
                self.ledger
                    .corrections
                    .iter()
                    .any(|c| c.original == id)
                    .into(),
            ],
        )?;
        Ok(CorrectionPolicy {
            payer: MemberId(out[19] as u8),
            payee: MemberId(out[20] as u8),
            units: out[21],
            overdraft: out[22] != 0,
        })
    }

    pub(crate) fn correction_capacity(&self, id: u64) -> Result<(), Error> {
        let mut frame = [0; 19];
        frame[0] = 2;
        frame[16] = self.ledger.corrections.len() as i64;
        frame[17] = crate::ledger::CORRECTIONS as i64;
        frame[18] = self
            .ledger
            .corrections
            .iter()
            .any(|c| c.original == id)
            .into();
        policy(41, &frame)
    }
}
