//! Loans: projections, plans, interest and postings.
use super::*;

#[derive(Debug)]
pub(crate) struct LoanPlan {
    pub status: crate::loans::LoanStatus,
    pub lender: MemberId,
    pub borrower: MemberId,
    pub draw: i64,
    pub next_due: u64,
    pub principal: i64,
    pub accrued: u64,
    pub updated: u64,
    pub recycle: Option<usize>,
}

impl ArtPlan {
    pub(crate) fn install(&self, art: &mut crate::commerce::Artwork) {
        art.owner = self.owner;
        art.price = self.price;
        art.equipped = self.equipped;
        art.revision = self.revision;
    }
}

pub(crate) fn loan_tag(status: crate::loans::LoanStatus) -> i64 {
    use crate::loans::LoanStatus;
    match status {
        LoanStatus::Offered => 0,
        LoanStatus::Armed => 1,
        LoanStatus::Active => 2,
        LoanStatus::Paid => 3,
        LoanStatus::Declined => 4,
        LoanStatus::Cancelled => 5,
        LoanStatus::Requested => 6,
    }
}

pub(super) fn loan_status(tag: i64) -> Result<crate::loans::LoanStatus, Error> {
    use crate::loans::LoanStatus;
    Ok(match tag {
        0 => LoanStatus::Offered,
        1 => LoanStatus::Armed,
        2 => LoanStatus::Active,
        3 => LoanStatus::Paid,
        4 => LoanStatus::Declined,
        5 => LoanStatus::Cancelled,
        6 => LoanStatus::Requested,
        _ => return Err(Error::Unavailable),
    })
}

pub(crate) fn loan_projection(
    state: Option<&State>,
    loan: &crate::loans::Loan,
    viewer: Option<&crate::domain::Member>,
    now: u64,
) -> [i64; 64] {
    loan_projection_details(state, loan, viewer, now, false, None)
}

pub(super) fn loan_projection_details(
    state: Option<&State>,
    loan: &crate::loans::Loan,
    viewer: Option<&crate::domain::Member>,
    now: u64,
    accrual_failed: bool,
    subject: Option<MemberId>,
) -> [i64; 64] {
    let borrower = state.and_then(|s| s.member(loan.terms.borrower).ok());
    let lender = state.and_then(|s| s.member(loan.lender).ok());
    call(
        16,
        &[
            loan_tag(loan.status),
            viewer
                .is_some_and(|m| m.role == crate::domain::Role::Nana)
                .into(),
            viewer.map_or(0, |m| m.id.0.into()),
            loan.lender.0.into(),
            loan.terms.borrower.0.into(),
            borrower.is_some().into(),
            lender.is_some().into(),
            borrower.is_some_and(|m| m.disabled).into(),
            lender.is_some_and(|m| m.disabled).into(),
            borrower.map_or(0, |m| m.balance),
            lender.map_or(0, |m| m.balance),
            loan.terms.amount,
            borrower
                .is_some_and(|b| state.unwrap().credit_blocked & (1u32 << (b.id.0 - 1)) != 0)
                .into(),
            loan.next_due_at as i64,
            now.min(i64::MAX as u64) as i64,
            loan.principal_due,
            loan.interest_due,
            loan.attempted_balance,
            accrual_failed.into(),
            subject.map_or(0, |m| m.0.into()),
        ],
    )
    .expect("initialized loan projection")
}

pub(crate) fn loan_included(
    state: &State,
    loan: &crate::loans::Loan,
    viewer: &crate::domain::Member,
    subject: Option<MemberId>,
) -> bool {
    loan_projection_details(Some(state), loan, Some(viewer), 0, false, subject)[24] == 1
}

pub(crate) fn loan_view_values(
    state: &State,
    loan: &crate::loans::Loan,
    now: u64,
) -> (i64, i64, &'static str) {
    let mut accrued = loan.clone();
    let projection = loan_projection(Some(state), loan, None, now);
    let failed = projection[27] == 1 && accrued.accrue(now).is_err();
    let projection = loan_projection_details(Some(state), loan, None, now, failed, None);
    let reason = match projection[23] {
        0 => "",
        1 => "An account is disabled",
        2 => "Clock or arithmetic limit; payment is paused",
        3 => "Waiting for a zero balance",
        4 => "Credit does not fund loan payments",
        5 => "Waiting for lender funds",
        6 => "Ready for automatic funding",
        _ => unreachable!("projected loan waiting reason"),
    };
    (accrued.interest, projection[26], reason)
}

pub(crate) struct LoanSummary {
    pub outstanding: i64,
    pub overdue: i64,
    pub active: usize,
    pub annual_percent: Option<f64>,
}

pub(crate) fn loan_summary(state: &State) -> LoanSummary {
    let mut totals = [0; 5];
    for loan in &state.loans {
        let mut frame = [0; 64];
        frame[..6].copy_from_slice(&[
            loan_tag(loan.status),
            loan.principal,
            loan.principal_due,
            loan.interest_due,
            loan.terms.rate_bps.into(),
            loan.terms.rate_days.into(),
        ]);
        frame[6..11].copy_from_slice(&totals);
        let result = call(19, &frame).expect("validated loan summary row");
        totals.copy_from_slice(&result[6..11]);
    }
    let mut frame = [0; 64];
    frame[0] = -1;
    frame[6..11].copy_from_slice(&totals);
    frame[11] = 1;
    let result = call(19, &frame).expect("validated loan summary total");
    LoanSummary {
        outstanding: result[6],
        overdue: result[7],
        active: result[8] as usize,
        annual_percent: (result[12] == 1).then(|| f64::from_bits(result[13] as u64)),
    }
}

impl State {
    pub(crate) fn loan_plan(
        &self,
        actor: MemberId,
        c: &Command,
        now: u64,
    ) -> Result<LoanPlan, Error> {
        let mut frame = [0; 64];
        frame[1] = actor.0.into();
        frame[2] = now.min(i64::MAX as u64) as i64;
        let (action, terms, id) = match c {
            Command::OfferLoan { terms } => (0, Some(terms), None),
            Command::RequestLoan { terms } => (1, Some(terms), None),
            Command::RespondLoan { terms, loan } => (2, Some(terms), Some(*loan)),
            Command::AcceptLoan { loan } => (3, None, Some(*loan)),
            Command::CloseLoan { loan } => (4, None, Some(*loan)),
            Command::RepayLoan { loan, .. } => (5, None, Some(*loan)),
            Command::RunLoan {
                loan,
                expected_updated_at,
            } => {
                frame[21] = (*expected_updated_at).min(i64::MAX as u64) as i64;
                (6, None, Some(*loan))
            }
            _ => return Err(Error::InvalidInput),
        };
        frame[0] = action;
        let loan = id.and_then(|id| self.loan(id).ok());
        let terms = terms.or_else(|| loan.map(|l| &l.terms));
        if let Some(t) = terms {
            let b = self.member(t.borrower).ok();
            frame[3] = b.is_some().into();
            frame[4] = b.is_some_and(|m| m.disabled).into();
            frame[5] = t.borrower.0.into();
            frame[6] = t.amount;
            frame[7] = t.installment;
            frame[8] = t.rate_days.into();
            frame[9] = t.payment_days.into();
            frame[10] = t.memo.chars().any(char::is_control).into();
            frame[17] = t.credit.into();
        }
        if let Some(l) = loan {
            frame[11] = 1;
            frame[12] = loan_tag(l.status);
            frame[13] = l.terms.borrower.0.into();
            frame[14] = l.lender.0.into();
            let lender = self.member(l.lender).ok();
            frame[15] = lender.is_some().into();
            frame[16] = lender.is_some_and(|m| m.disabled).into();
            frame[22] = l.updated_at as i64;
            frame[23] = loan_projection(Some(self), l, None, now)[22];
            frame[24] = l.principal;
            frame[25] = l.accrued_at as i64;
            frame[26] = l.next_due_at as i64;
        }
        let mut book = [0; 64];
        book[0] = actor.0.into();
        book[1] = self.loans.len() as i64;
        for (index, loan) in self.loans.iter().enumerate() {
            book[index + 2] = i64::from(loan.lender.0) * 8 + loan_tag(loan.status);
        }
        let book = call(18, &book)?;
        frame[18] = book[34];
        frame[19] = self.loans.is_full().into();
        frame[20] = (book[35] != 0).into();
        let out = call(15, &frame)?;
        let plan = LoanPlan {
            status: loan_status(out[30])?,
            lender: MemberId(out[31] as u8),
            borrower: MemberId(out[32] as u8),
            draw: out[33],
            next_due: out[34] as u64,
            principal: out[35],
            accrued: out[36] as u64,
            updated: out[37] as u64,
            recycle: if action <= 1 && self.loans.is_full() {
                let mut rows = heapless::Vec::<(i64, i64), 32>::new();
                for (index, loan) in self.loans.iter().enumerate() {
                    rows.push((
                        if book[35] & (1i64 << index) != 0 {
                            0
                        } else {
                            -1
                        },
                        loan.id as i64,
                    ))
                    .unwrap();
                }
                Some(oldest_record(&rows)?.ok_or(Error::Capacity)?)
            } else {
                None
            },
        };
        if plan.draw > 0 {
            self.validate_posting(plan.lender, plan.borrower, plan.draw, false)?;
        }
        if out[38] != 0 {
            return Err(Error::Overflow);
        }
        Ok(plan)
    }
}

pub(crate) fn loan_validation(
    result: &crate::loans::Settlement,
) -> Result<Option<(MemberId, MemberId, i64)>, Error> {
    let out = call(
        8,
        &[
            result.draw.into(),
            result.loan.terms.amount,
            result.principal_paid,
            result.interest_paid,
            result.loan.lender.0.into(),
            result.loan.terms.borrower.0.into(),
        ],
    )?;
    Ok((out[30] != 0).then_some((MemberId(out[28] as u8), MemberId(out[29] as u8), out[27])))
}

pub(crate) fn accrue(loan: &mut crate::loans::Loan, now: u64) -> Result<(), Error> {
    let out = call(
        5,
        &[
            loan.principal,
            loan.terms.rate_bps.into(),
            loan.terms.rate_days.into(),
            i64::try_from(now).map_err(|_| Error::Overflow)?,
            i64::try_from(loan.accrued_at).map_err(|_| Error::Overflow)?,
            loan.interest,
            i64::try_from(loan.remainder).map_err(|_| Error::Overflow)?,
        ],
    )?;
    loan.interest = out[7];
    loan.remainder = out[8] as u64;
    loan.accrued_at = out[9] as u64;
    Ok(())
}

pub(crate) fn loan_denominator(days: u16) -> u64 {
    call(5, &[0, 0, days.into(), 0, 0, 0, 0]).expect("validated loan interest denominator")[10]
        as u64
}

#[derive(Debug)]
pub(crate) struct LoanPosting {
    pub from: MemberId,
    pub to: MemberId,
    pub amount: i64,
    pub kind: crate::domain::EconomicKind,
    pub offset: u64,
}

impl State {
    pub(super) fn prepare_loan_postings(
        &self,
        plan: &mut Prepared,
        values: &[i64; 6],
    ) -> Result<(), Error> {
        let out = call(8, values)?;
        if !(0..=2).contains(&out[16]) {
            return Err(Error::Unavailable);
        }
        for index in 0..out[16] as usize {
            let base = 17 + index * 5;
            let kind = match out[base + 3] {
                3 => crate::domain::EconomicKind::LoanPrincipal,
                4 => crate::domain::EconomicKind::Interest,
                _ => return Err(Error::Unavailable),
            };
            let (from, to, amount) = (
                MemberId(out[base] as u8),
                MemberId(out[base + 1] as u8),
                out[base + 2],
            );
            self.prepare_leg(plan, from, to, amount, false)?;
            plan.loan_postings
                .push(LoanPosting {
                    from,
                    to,
                    amount,
                    kind,
                    offset: out[base + 4] as u64,
                })
                .map_err(|_| Error::Unavailable)?;
        }
        Ok(())
    }

    pub(crate) fn take_loan_postings(&mut self) -> heapless::Vec<LoanPosting, 2> {
        std::mem::take(&mut self.prepared.loan_postings)
    }
}
