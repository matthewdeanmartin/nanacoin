//! Optional Windows DLL / ESP-IDF static boundary, with no Rust fallback.
mod art;
mod forex;
mod identity;
mod invariants;
mod listings;
mod loans;
mod lottery;
mod offers;
mod reform;
pub(crate) use art::*;
pub(crate) use forex::*;
pub(crate) use identity::*;
use invariants::*;
pub(crate) use listings::*;
pub(crate) use loans::*;
pub(crate) use lottery::*;
pub(crate) use offers::*;
pub(crate) use reform::*;

use crate::domain::Error;
use crate::domain::{Command, Event, MemberId, Side, State, Transaction};
#[cfg(target_os = "windows")]
use libloading::Library;
use std::sync::{Mutex, OnceLock};

type BankCall = unsafe extern "C" fn(i32, *mut i64) -> i32;
#[cfg(target_os = "windows")]
type Metadata = unsafe extern "C" fn() -> i32;
#[cfg(target_os = "windows")]
type Capabilities = unsafe extern "C" fn() -> u64;
struct Kernel {
    // Keeps the entry point and the GnuCOBOL runtime alive.
    #[cfg(target_os = "windows")]
    _library: Library,
    bank: BankCall,
}
static KERNEL: OnceLock<Result<Mutex<Kernel>, String>> = OnceLock::new();

#[cfg(target_os = "espidf")]
unsafe extern "C" {
    fn nc_bank_abi() -> i32;
    fn nc_bank_slots() -> i32;
    fn nc_bank_capabilities() -> u64;
    fn nc_bank_v7(operation: i32, slots: *mut i64) -> i32;
}

fn kernel() -> Result<&'static Mutex<Kernel>, &'static str> {
    KERNEL
        .get_or_init(|| {
            #[cfg(target_os = "windows")]
            {
                let path = std::env::var_os("NANACOIN_COBOL_DLL")
                    .ok_or("Set NANACOIN_COBOL_DLL to the built banking DLL")?;
                let path = std::path::PathBuf::from(path);
                if !path.is_absolute() {
                    return Err("NANACOIN_COBOL_DLL must be absolute".into());
                }
                // LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR requires a Windows-normalized
                // fully qualified path, including when the caller supplied C:/... .
                let path = std::fs::canonicalize(path).map_err(|e| e.to_string())?;
                // SAFETY: explicitly selected local library built from cobol/bridge.c.
                // nc_bank_v7 uses fixed-width scalars, has no retained Rust pointers,
                // and all calls are serialized. The Library owns the symbol lifetime.
                unsafe {
                    let library: Library = libloading::os::windows::Library::load_with_flags(
                        path,
                        libloading::os::windows::LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR
                            | libloading::os::windows::LOAD_LIBRARY_SEARCH_DEFAULT_DIRS,
                    )
                    .map_err(|e| format!("{e:?}"))?
                    .into();
                    let abi = library
                        .get::<Metadata>(b"nc_bank_abi\0")
                        .map_err(|e| e.to_string())?;
                    let slots = library
                        .get::<Metadata>(b"nc_bank_slots\0")
                        .map_err(|e| e.to_string())?;
                    let capabilities = library
                        .get::<Capabilities>(b"nc_bank_capabilities\0")
                        .map_err(|e| e.to_string())?;
                    if abi() != 7 || slots() != 64 || capabilities() != 0xFFFFFFFFFFFFFFFE {
                        return Err("COBOL banking ABI mismatch; rebuild the module".into());
                    }
                    let bank = *library
                        .get::<BankCall>(b"nc_bank_v7\0")
                        .map_err(|e| e.to_string())?;
                    Ok(Mutex::new(Kernel {
                        _library: library,
                        bank,
                    }))
                }
            }
            #[cfg(target_os = "espidf")]
            {
                // SAFETY: the build requires an explicitly generated target
                // module with this ABI. Static symbols live for the process.
                // The same mutex serializes initialization and every entry.
                unsafe {
                    if nc_bank_abi() != 7
                        || nc_bank_slots() != 64
                        || nc_bank_capabilities() != 0xFFFFFFFFFFFFFFFE
                    {
                        return Err("COBOL banking ABI mismatch; rebuild the target module".into());
                    }
                }
                Ok(Mutex::new(Kernel { bank: nc_bank_v7 }))
            }
        })
        .as_ref()
        .map_err(String::as_str)
}

fn call(operation: i32, inputs: &[i64]) -> Result<[i64; 64], Error> {
    let mut frame = [0; 64];
    frame[..inputs.len()].copy_from_slice(inputs);
    let guard = kernel()
        .map_err(|_| Error::Unavailable)?
        .lock()
        .map_err(|_| Error::Unavailable)?;
    // SAFETY: the ABI owns exactly 64 initialized i64 slots for this call. The
    // module retains no pointers; the mutex serializes GnuCOBOL runtime state.
    let result = unsafe { (guard.bank)(operation, frame.as_mut_ptr()) };
    match result {
        0 => Ok(frame),
        1 => Err(Error::InvalidInput),
        2 => Err(Error::Overflow),
        3 => Err(Error::InsufficientFunds),
        4 => Err(Error::Conflict),
        5 => Err(Error::Forbidden),
        6 => Err(Error::Disabled),
        7 => Err(Error::NotFound),
        8 => Err(Error::Capacity),
        11 => Err(Error::ListingClosed),
        12 => Err(Error::SelfDeal),
        13 => Err(Error::BotGoodDeed),
        14 => Err(Error::OfferClosed),
        15 => Err(Error::OfferSettled),
        16 => Err(Error::MemberQuoteLimit),
        17 => Err(Error::MemberLoanLimit),
        18 => Err(Error::StaleRequest),
        19 => Err(Error::CorruptJournal),
        _ => Err(Error::Unavailable),
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct PostingPlan {
    pub debit: i64,
    pub credit: i64,
}

pub(crate) fn market_view(values: &[i64]) -> Result<[i64; 64], Error> {
    call(62, values)
}

pub(crate) fn newest_first<T, const N: usize>(
    rows: &[T],
    id: impl Fn(&T) -> u64,
) -> Result<heapless::Vec<&T, N>, Error> {
    if rows.len() > N {
        return Err(Error::Capacity);
    }
    let mut consumed = [false; N];
    let mut result = heapless::Vec::new();
    while result.len() < rows.len() {
        let mut best = [-1, 0];
        for (chunk, records) in rows.chunks(30).enumerate() {
            let mut frame = [0; 64];
            frame[..4].copy_from_slice(&[12, records.len() as i64, best[0], best[1]]);
            for (local, row) in records.iter().enumerate() {
                let index = chunk * 30 + local;
                frame[4 + local * 2] = index as i64;
                frame[5 + local * 2] = if consumed[index] {
                    0
                } else {
                    ledger_number(id(row))
                };
            }
            best.copy_from_slice(&call(62, &frame)?[16..18]);
        }
        let index = usize::try_from(best[0]).map_err(|_| Error::Unavailable)?;
        let row = rows.get(index).ok_or(Error::Unavailable)?;
        if consumed[index] {
            return Err(Error::Unavailable);
        }
        consumed[index] = true;
        result.push(row).map_err(|_| Error::Capacity)?;
    }
    Ok(result)
}

pub(crate) fn wire_quantity(whole: u32, fraction: u32, digits: usize) -> Result<u32, Error> {
    let out = call(49, &[6, whole.into(), fraction.into(), digits as i64])?;
    Ok(out[16] as u32)
}

pub(crate) fn household_stats(state: &State, now: u64) -> [heapless::String<256>; 2] {
    use core::fmt::Write;
    fn stats(values: &[i64]) -> [i64; 64] {
        call(63, values).expect("valid household statistics ABI")
    }
    let n = ledger_number;
    let usable = |t: &Transaction| {
        stats(&[
            0,
            t.usd.into(),
            n(t.created_at),
            n(now),
            t.reverses.is_some().into(),
            state.ledger.reversed_by(t.id).is_some().into(),
        ])[16]
            != 0
    };
    let mut employment = [0, 0];
    for m in &state.members {
        let eligible = stats(&[
            1,
            m.disabled.into(),
            (m.role == crate::domain::Role::Nana).into(),
        ])[16];
        let labor = eligible != 0
            && state.history.iter().any(|t| {
                usable(t)
                    && stats(&[
                        2,
                        t.to.0.into(),
                        m.id.0.into(),
                        t.amount,
                        economic_tag(t.economic.kind),
                    ])[16]
                        != 0
            });
        let out = stats(&[5, eligible, labor.into(), employment[0], employment[1]]);
        employment.copy_from_slice(&out[16..18]);
    }
    let mut inflation = [0, 0];
    for thing in &state.things {
        let mut sales = [-1, -1, 0];
        for (index, t) in state.history.iter().enumerate().rev() {
            let eligible = usable(t)
                && stats(&[
                    3,
                    economic_tag(t.economic.kind),
                    n(t.economic.thing),
                    n(thing.id),
                    t.economic.quantity_milli.into(),
                    t.amount,
                ])[16]
                    != 0;
            let out = stats(&[
                12,
                eligible.into(),
                index as i64,
                sales[0],
                sales[1],
                sales[2],
            ]);
            sales.copy_from_slice(&out[16..19]);
        }
        if sales[2] == 2 {
            let latest = &state.history[sales[0] as usize];
            let previous = &state.history[sales[1] as usize];
            let latest_amount = state.current_amount(latest, latest.amount);
            let prior_amount = state.current_amount(previous, previous.amount);
            let out = stats(&[
                4,
                latest_amount.is_ok().into(),
                prior_amount.is_ok().into(),
                latest_amount.unwrap_or(0),
                latest.economic.quantity_milli.into(),
                prior_amount.unwrap_or(0),
                previous.economic.quantity_milli.into(),
                inflation[0],
                inflation[1],
            ]);
            inflation.copy_from_slice(&out[16..18]);
        }
    }
    let aggregates = stats(&[6, inflation[0], inflation[1], employment[0], employment[1]]);
    let mut first = heapless::String::new();
    let _ = first.push_str("Retained year\nInflation: ");
    if aggregates[16] != 0 {
        let _ = write!(first, "{:.1}%", f64::from_bits(aggregates[17] as u64));
    } else {
        let _ = first.push_str("No data");
    }
    if aggregates[18] != 0 {
        let _ = write!(
            first,
            "\nEmployment: {:.0}% ({}/{})",
            f64::from_bits(aggregates[19] as u64),
            employment[1],
            employment[0]
        );
    } else {
        let _ = first.push_str("\nEmployment: No data");
    }

    let mut exchange: Option<(u64, i64)> = None;
    for q in &state.quotes {
        let out = stats(&[
            7,
            (q.status == crate::forex::QuoteStatus::Filled).into(),
            q.coin_tx
                .is_some_and(|id| state.ledger.reversed_by(id).is_some())
                .into(),
            q.cash_tx
                .is_some_and(|id| state.ledger.reversed_by(id).is_some())
                .into(),
            exchange.is_some().into(),
            exchange.map_or(0, |v| n(v.0)),
            n(q.updated_at),
            q.cents_per_coin,
        ]);
        if out[16] != 0 {
            exchange = Some((q.updated_at, stats(&[11, q.cents_per_coin])[17]));
        }
    }
    for coin in state.history.iter().rev() {
        let candidate = stats(&[
            8,
            coin.usd.into(),
            coin.quote.is_some().into(),
            coin.reverses.is_some().into(),
            coin.amount,
            state.ledger.reversed_by(coin.id).is_some().into(),
            exchange.is_some().into(),
            exchange.map_or(0, |v| n(v.0)),
            n(coin.created_at),
        ]);
        if candidate[17] != 0 {
            break;
        }
        if candidate[16] == 0 {
            continue;
        }
        if let Some(cash) = state.history.iter().find(|cash| {
            stats(&[
                9,
                cash.usd.into(),
                (cash.quote == coin.quote).into(),
                cash.reverses.is_some().into(),
                cash.amount,
                state.ledger.reversed_by(cash.id).is_some().into(),
            ])[16]
                != 0
        }) {
            let amount = state.current_amount(coin, coin.amount);
            let out = stats(&[
                10,
                amount.is_ok().into(),
                amount.unwrap_or(0),
                cash.amount,
                state.decimals.into(),
            ]);
            if out[16] != 0 {
                exchange = Some((coin.created_at, out[17]));
                break;
            }
        }
    }
    let mut second = heapless::String::new();
    let _ = second.push_str("Interest: ");
    if let Some(percent) = loan_summary(state).annual_percent {
        let _ = write!(second, "{percent:.2}%/yr");
    } else {
        let _ = second.push_str("No active loans");
    }
    let _ = second.push_str("\nExchange: ");
    if let Some((_, bits)) = exchange {
        let _ = write!(second, "${:.2}/NC", f64::from_bits(bits as u64));
    } else {
        let _ = second.push_str("No trades");
    }
    [first, second]
}

impl LoanPlan {
    pub(crate) fn install(&self, loan: &mut crate::loans::Loan) {
        loan.status = self.status;
        loan.lender = self.lender;
        loan.terms.borrower = self.borrower;
        loan.next_due_at = self.next_due;
        loan.principal = self.principal;
        loan.accrued_at = self.accrued;
        loan.updated_at = self.updated;
    }
}

impl State {
    pub(crate) fn account_view_plan(
        &self,
        member: MemberId,
        usd: bool,
    ) -> Result<[i64; 64], Error> {
        let m = self.member(member).ok();
        call(
            62,
            &[
                7,
                member.0.into(),
                m.is_some().into(),
                usd.into(),
                self.issuance_balance,
                self.usd_issuance_balance,
                m.map_or(0, |m| m.balance),
                m.map_or(0, |m| m.usd_cents),
                m.is_some_and(|m| m.disabled).into(),
            ],
        )
    }
}

pub(crate) fn rescale(value: i64, exponent: i16, limit: i64) -> Result<i64, Error> {
    call(2, &[value, exponent.into(), limit]).map(|out| out[3])
}

pub(crate) fn annual_rate(rate: u32, days: u16) -> u32 {
    call(4, &[rate.into(), days.into()]).expect("valid annual rate ABI")[2] as u32
}

pub(crate) fn policy(operation: i32, inputs: &[i64]) -> Result<(), Error> {
    call(operation, inputs).map(|_| ())
}

pub(crate) fn ledger(inputs: &[i64]) -> Result<[i64; 64], Error> {
    call(53, inputs)
}

pub(crate) fn activity(inputs: &[i64]) -> Result<[i64; 64], Error> {
    call(54, inputs)
}

pub(crate) fn ledger_number(value: u64) -> i64 {
    // Values above the signed ABI range necessarily exceed current ordinals/pages.
    // Saturation preserves comparisons and clamped limits for hostile cursors.
    i64::try_from(value).unwrap_or(i64::MAX)
}

pub(crate) fn ledger_transaction(tx: &Transaction) -> [i64; 64] {
    ledger(&[
        0,
        tx.amount,
        tx.reverses.is_some().into(),
        tx.listing.is_some().into(),
        tx.loan.is_some().into(),
        tx.lotto.is_some().into(),
        tx.quote.is_some().into(),
        tx.from.0.into(),
        tx.to.0.into(),
    ])
    .expect("valid ledger row ABI")
}

pub(crate) fn ledger_debit(amount: i64) -> i64 {
    ledger(&[7, amount]).expect("valid ledger amount ABI")[16]
}

pub(crate) fn ledger_minimum(rows: &[Transaction]) -> Option<usize> {
    let mut best: Option<(usize, i64)> = None;
    for (chunk, rows) in rows.chunks(60).enumerate() {
        let mut frame = [0; 64];
        frame[0] = 8;
        frame[1] = rows.len() as i64;
        for (i, t) in rows.iter().enumerate() {
            frame[i + 2] = ledger_number(t.meta.ordinal);
        }
        let out = ledger(&frame).expect("valid ledger selection ABI");
        let candidate = (chunk * 60 + out[62] as usize, out[63]);
        if best.is_none_or(|(_, value)| {
            ledger(&[8, 2, candidate.1, value]).expect("valid ledger merge ABI")[62] == 0
        }) {
            best = Some(candidate);
        }
    }
    best.map(|(index, _)| index)
}

pub(crate) fn recyclable(kind: i64, protected: bool, dependencies: bool) -> bool {
    call(28, &[kind, protected.into(), dependencies.into()]).expect("valid recycling policy ABI")[3]
        != 0
}

pub(crate) fn settle(
    mut loan: crate::loans::Loan,
    amount: Option<i64>,
    now: u64,
    balance: i64,
    blocked: bool,
    borrower_disabled: bool,
    lender_disabled: bool,
) -> Result<crate::loans::Settlement, Error> {
    use crate::loans::LoanStatus;
    let status = match loan.status {
        LoanStatus::Active => 1,
        LoanStatus::Armed => 2,
        _ => 0,
    };
    let mut frame = [0; 34];
    frame[..20].copy_from_slice(&[
        status,
        amount.is_some().into(),
        amount.unwrap_or(0),
        now.min(i64::MAX as u64) as i64,
        balance,
        blocked.into(),
        loan.principal,
        loan.interest,
        loan.remainder as i64,
        loan.accrued_at as i64,
        loan.next_due_at as i64,
        loan.principal_due,
        loan.interest_due,
        loan.attempted_balance,
        loan.terms.amount,
        loan.terms.rate_bps.into(),
        loan.terms.rate_days.into(),
        loan.terms.payment_days.into(),
        loan.terms.installment,
        borrower_disabled.into(),
    ]);
    frame[33] = lender_disabled.into();
    let out = call(6, &frame)?;
    loan.status = if out[20] == 3 {
        LoanStatus::Paid
    } else {
        LoanStatus::Active
    };
    loan.principal = out[21];
    loan.interest = out[22];
    loan.remainder = out[23] as u64;
    loan.accrued_at = out[24] as u64;
    loan.next_due_at = out[25] as u64;
    loan.principal_due = out[26];
    loan.interest_due = out[27];
    loan.attempted_balance = out[28];
    loan.updated_at = out[29] as u64;
    Ok(crate::loans::Settlement {
        loan,
        principal_paid: out[30],
        interest_paid: out[31],
        draw: out[32] == 1,
    })
}

pub fn initialize() -> Result<(), &'static str> {
    kernel()?;
    // Initialize libcob on the shallow startup stack, before journal replay
    // and invariant checks add their banking frames. Rescaling zero is a
    // stateless query and also warms the generated module.
    call(2, &[0])
        .map(|_| ())
        .map_err(|_| "COBOL runtime initialization failed")
}

impl State {
    fn audit_plan(
        &self,
        event: &Event,
        identity: Option<&IdentityPlan>,
    ) -> Result<(crate::ledger::Audit, bool), Error> {
        use crate::domain::Role;
        use crate::ledger::{Audit, AuditAction, AUDIT_CACHE};
        let mut f = [0; 12];
        f[1] = 8;
        f[3] = identity.map_or(0, |p| p.id.0.into());
        f[10] = self.ledger.audit.len() as i64;
        f[11] = AUDIT_CACHE as i64;
        match &event.command {
            Command::Provision { .. } => f[1] = 0,
            Command::CreateMember { role, .. } => {
                f[1] = 1;
                f[4] = (*role == Role::Nana).into();
            }
            Command::CreateBot { .. } => f[1] = 2,
            Command::AddMember { .. } => f[1] = 3,
            Command::UpdateMember {
                member,
                display_name,
                password,
                role,
                disabled,
                ..
            } => {
                f[1] = 4;
                f[2] = member.0.into();
                f[4] = (*role == Some(Role::Nana)).into();
                f[5] = role.is_some().into();
                f[6] = disabled.is_some().into();
                f[7] = (*disabled == Some(true)).into();
                f[8] = password.is_some().into();
                f[9] = display_name.is_some().into();
            }
            Command::MigrateMember { member, .. } => {
                f[1] = 5;
                f[2] = member.0.into();
            }
            Command::SetApiKey { member, .. } => {
                f[1] = 6;
                f[2] = member.0.into();
            }
            Command::SetReadKey { member, .. } => {
                f[1] = 7;
                f[2] = member.0.into();
            }
            _ => {}
        }
        let out = call(57, &f)?;
        let action = if out[16] == 0 {
            AuditAction::Business(event.command.clone())
        } else {
            let name = match (out[18], &event.command) {
                (0, _) => crate::domain::Name::new(),
                (
                    1,
                    Command::Provision { display_name, .. }
                    | Command::CreateMember { display_name, .. }
                    | Command::CreateBot { display_name, .. },
                ) => display_name.clone(),
                (2, Command::MigrateMember { username, .. }) => username.clone(),
                (3, Command::AddMember { name, .. }) => name.clone(),
                (4, Command::UpdateMember { display_name, .. }) => display_name
                    .as_ref()
                    .expect("prepared audit display")
                    .clone(),
                _ => return Err(Error::Unavailable),
            };
            AuditAction::Identity {
                member: MemberId(out[17] as u8),
                name,
                role: (out[19] != 0).then_some(if out[20] == 1 { Role::Nana } else { Role::User }),
                disabled: (out[21] != 0).then_some(out[22] != 0),
                credentials_changed: out[23] != 0,
                created: out[24] != 0,
            }
        };
        Ok((
            Audit {
                sequence: event.sequence,
                actor: event.actor,
                at: event.timestamp,
                action,
            },
            out[25] != 0,
        ))
    }
}

#[derive(Debug, Default)]
pub(crate) struct Prepared {
    loan_reference: bool,
    pub audit: Option<(crate::ledger::Audit, bool)>,
    pub identity: Option<IdentityPlan>,
    legs: heapless::Vec<Leg, 2>,
    loan_postings: heapless::Vec<LoanPosting, 2>,
    consumed: usize,
    pub loan: Option<crate::loans::Settlement>,
    pub loan_policy: Option<LoanPlan>,
    pub lotto: Option<LottoPlan>,
    pub reform: Option<ReformPlan>,
    pub correction_policy: Option<CorrectionPolicy>,
    pub conversions: heapless::Vec<i64, 1024>,
    pub fulfillment: Option<crate::fulfillment::Status>,
    pub correction: Option<crate::ledger::Correction>,
    pub offer: Option<OfferPlan>,
    pub listing: Option<ListingPlan>,
    pub quote: Option<QuotePlan>,
    pub gift: Option<GiftPlan>,
    pub art: Option<ArtPlan>,
    pub gift_refund: Option<(u64, i64)>,
    pub reversed_offers: u32,
    pub new_fulfillment: Option<(
        crate::fulfillment::Kind,
        crate::fulfillment::Status,
        Option<usize>,
    )>,
    pub reversed_fulfillment: Option<(usize, crate::fulfillment::Status)>,
}

#[derive(Debug)]
struct Leg {
    from: MemberId,
    to: MemberId,
    amount: i64,
    usd: bool,
    balances: PostingPlan,
    credit_blocked: u32,
    flows: [i128; crate::ledger::FLOW_COUNT],
}

impl State {
    fn fulfillment_recycle_index(&self) -> Result<Option<usize>, Error> {
        use crate::fulfillment::Status;
        for (chunk, rows) in self.fulfillments.chunks(31).enumerate() {
            let mut frame = [0; 64];
            frame[0] = rows.len() as i64;
            for (index, f) in rows.iter().enumerate() {
                frame[1 + index * 2] = match f.status {
                    Status::Todo => 0,
                    Status::Done => 1,
                    Status::Disputed => 2,
                    Status::Reversed => 3,
                };
                frame[2 + index * 2] = self.history.iter().any(|t| t.id == f.transaction).into();
            }
            let index = call(47, &frame)?[63];
            if index >= 0 {
                return Ok(Some(chunk * 31 + index as usize));
            }
        }
        Ok(None)
    }

    pub(crate) fn validate_fulfillment_capacity(&self, c: &Command) -> Result<(), Error> {
        let (category, amount, kind) = match c {
            Command::Buy { .. } | Command::AcceptOffer { .. } => (1, 0, 0),
            Command::ClassifiedTransfer {
                amount, economic, ..
            } => (2, *amount, physical_kind(economic.kind)),
            _ => (0, 0, 0),
        };
        let full = self.fulfillments.len() == crate::fulfillment::CAPACITY;
        let recyclable = if full {
            self.fulfillment_recycle_index()?.is_some()
        } else {
            false
        };
        call(
            45,
            &[category, amount, kind, full.into(), recyclable.into()],
        )
        .map(|_| ())
    }

    fn bank_balance(&self, id: MemberId, usd: bool) -> i64 {
        if id == MemberId(0) {
            if usd {
                self.usd_issuance_balance
            } else {
                self.issuance_balance
            }
        } else if id == crate::lotto::ESCROW {
            self.lotto_escrow
        } else {
            // A member creation's grant targets the member about to be inserted.
            self.member(id)
                .map_or(0, |m| if usd { m.usd_cents } else { m.balance })
        }
    }

    fn prepare_leg(
        &self,
        plan: &mut Prepared,
        from: MemberId,
        to: MemberId,
        amount: i64,
        usd: bool,
    ) -> Result<(), Error> {
        let balance = |id| {
            let mut value = self.bank_balance(id, usd);
            for leg in &plan.legs {
                if leg.usd == usd {
                    if leg.from == id {
                        value = leg.balances.debit;
                    }
                    if leg.to == id {
                        value = leg.balances.credit;
                    }
                }
            }
            value
        };
        // Business permission/funds checks already ran. The publication plan
        // chooses empty or same-wallet legs as well as the resulting balances.
        let out = call(
            1,
            &[
                balance(from),
                balance(to),
                amount,
                (from == MemberId(0)).into(),
                1,
                usd.into(),
                0,
                0,
                1,
                (from == to).into(),
                from.0.into(),
                to.0.into(),
                plan.loan_reference.into(),
                plan.legs
                    .last()
                    .map_or(self.credit_blocked, |leg| leg.credit_blocked)
                    .into(),
            ],
        )?;
        if out[16] == 0 {
            return Ok(());
        }
        let balances = PostingPlan {
            debit: out[6],
            credit: out[7],
        };
        plan.legs
            .push(Leg {
                from,
                to,
                amount,
                usd,
                balances,
                credit_blocked: out[17] as u32,
                flows: [0; crate::ledger::FLOW_COUNT],
            })
            .map_err(|_| Error::Capacity)
    }

    pub(crate) fn prepare_bank(&mut self, event: &Event) -> Result<(), Error> {
        let identity = self.identity_plan(event)?;
        let audit = self.audit_plan(event, identity.as_ref())?;
        let loan_reference = match &event.command {
            Command::AcceptLoan { .. } | Command::RepayLoan { .. } | Command::RunLoan { .. } => {
                true
            }
            Command::Reverse { transaction, .. } | Command::Refund { transaction, .. } => {
                self.original_payment(*transaction)?.loan.is_some()
            }
            _ => false,
        };
        let mut plan = Prepared {
            loan_reference,
            identity,
            audit: Some(audit),
            ..Prepared::default()
        };
        let actor = event.actor;
        match &event.command {
            Command::Reverse { transaction, .. } => {
                plan.correction_policy = Some(self.correction_policy(actor, *transaction, None)?)
            }
            Command::Refund {
                transaction,
                amount,
                ..
            } => {
                plan.correction_policy =
                    Some(self.correction_policy(actor, *transaction, Some(*amount))?)
            }
            _ => {}
        }
        if matches!(
            event.command,
            Command::CreateLotto { .. } | Command::BuyTickets { .. } | Command::RunLotto { .. }
        ) {
            plan.lotto = Some(self.lotto_plan(actor, &event.command, event.timestamp)?);
        }
        if matches!(
            event.command,
            Command::OfferLoan { .. }
                | Command::RequestLoan { .. }
                | Command::RespondLoan { .. }
                | Command::AcceptLoan { .. }
                | Command::CloseLoan { .. }
                | Command::RepayLoan { .. }
                | Command::RunLoan { .. }
        ) {
            plan.loan_policy = Some(self.loan_plan(actor, &event.command, event.timestamp)?);
        }
        if let Command::Commerce { action } = &event.command {
            if matches!(
                action,
                crate::commerce::Action::MintArt { .. }
                    | crate::commerce::Action::ListArt { .. }
                    | crate::commerce::Action::BuyArt { .. }
                    | crate::commerce::Action::GiftArt { .. }
                    | crate::commerce::Action::EquipArt { .. }
            ) {
                plan.art = Some(self.art_plan(actor, action, event.sequence)?);
            }
            if matches!(
                action,
                crate::commerce::Action::CreateRequest { .. }
                    | crate::commerce::Action::CloseRequest { .. }
                    | crate::commerce::Action::Contribute { .. }
            ) {
                plan.gift = Some(self.gift_plan(actor, action, event.timestamp)?);
            }
        }
        if matches!(
            event.command,
            Command::PostQuote { .. } | Command::TakeQuote { .. } | Command::CancelQuote { .. }
        ) {
            plan.quote = Some(self.quote_plan(actor, &event.command, event.timestamp)?);
        }
        if matches!(
            event.command,
            Command::MakeOffer { .. }
                | Command::AcceptOffer { .. }
                | Command::UnacceptOffer { .. }
                | Command::DeclineOffer { .. }
                | Command::WithdrawOffer { .. }
        ) {
            plan.offer = Some(self.offer_plan(actor, &event.command, event.timestamp)?);
        }
        if matches!(
            event.command,
            Command::List { .. }
                | Command::ClassifiedList { .. }
                | Command::Cancel { .. }
                | Command::UpdateListing { .. }
                | Command::Buy { .. }
        ) {
            plan.listing = Some(self.listing_plan(actor, &event.command, event.timestamp)?);
        }
        match &event.command {
            Command::SetFulfillment {
                transaction,
                action,
                reason,
            } => {
                let f = self
                    .fulfillments
                    .iter()
                    .find(|f| f.transaction == *transaction)
                    .ok_or(Error::NotFound)?;
                plan.fulfillment = Some(fulfillment(f, actor, *action, reason)?);
            }
            Command::ReformCurrency {
                decimals, power, ..
            } => self.prepare_reform_numbers(&mut plan, *decimals, *power)?,
            Command::Issue { to, amount, .. } => {
                self.prepare_leg(&mut plan, MemberId(0), *to, *amount, false)?
            }
            Command::Retire { from, amount, .. } => {
                self.prepare_leg(&mut plan, *from, MemberId(0), *amount, false)?
            }
            Command::Transfer { to, amount, .. }
            | Command::ClassifiedTransfer { to, amount, .. } => {
                self.prepare_leg(&mut plan, actor, *to, *amount, false)?
            }
            Command::CreateMember { grant, .. } | Command::CreateBot { grant, .. } => {
                let id = plan.identity.as_ref().expect("prepared member identity").id;
                self.prepare_leg(&mut plan, MemberId(0), id, *grant, false)?;
            }
            Command::Buy { listing } => {
                let l = self.listing(*listing)?;
                let p = plan.listing.as_ref().expect("prepared listing");
                let (from, to) = (p.payer, p.payee);
                self.prepare_leg(&mut plan, from, to, l.price, false)?;
            }
            Command::Reverse { transaction, .. } | Command::Refund { transaction, .. } => {
                let tx = self.original_payment(*transaction)?;
                let p = plan.correction_policy.expect("prepared correction policy");
                let units = p.units;
                self.prepare_leg(
                    &mut plan,
                    p.payer,
                    p.payee,
                    self.current_amount(tx, units)?,
                    tx.usd,
                )?;
            }
            Command::IssueUsd { to, cents, .. } => {
                self.prepare_leg(&mut plan, MemberId(0), *to, *cents, true)?
            }
            Command::TakeQuote { quote } => {
                let q = self.quote(*quote)?;
                let p = plan.quote.as_ref().expect("prepared quote");
                let (seller, buyer, cents) = (p.seller, p.buyer, p.cents);
                self.prepare_leg(&mut plan, seller, buyer, q.coins, false)?;
                self.prepare_leg(&mut plan, buyer, seller, cents, true)?;
            }
            Command::AcceptOffer { offer } => {
                let o = self.offer(*offer)?;
                let p = plan.offer.as_ref().expect("prepared offer");
                let (from, to) = (p.payer, p.payee);
                self.prepare_leg(&mut plan, from, to, o.amount, false)?;
            }
            Command::UnacceptOffer { offer, .. } => {
                let o = self.offer(*offer)?;
                let s = o.settlement().ok_or(Error::Conflict)?;
                self.prepare_leg(&mut plan, s.payee, s.payer, o.amount, false)?;
            }
            Command::Commerce { action } => match action {
                crate::commerce::Action::Contribute { amount, .. } => {
                    let to = plan.gift.as_ref().expect("prepared gift").owner;
                    self.prepare_leg(&mut plan, actor, to, *amount, false)?;
                }
                crate::commerce::Action::BuyArt { .. } => {
                    let p = plan.art.as_ref().expect("prepared art sale");
                    let (seller, amount) = (p.seller, p.amount);
                    self.prepare_leg(&mut plan, actor, seller, amount, false)?;
                }
                _ => {}
            },
            Command::AcceptLoan { .. } => {
                let p = plan.loan_policy.as_ref().expect("prepared loan acceptance");
                let (from, to, amount) = (p.lender, p.borrower, p.draw);
                self.prepare_loan_postings(
                    &mut plan,
                    &[1, amount, 0, 0, from.0.into(), to.0.into()],
                )?;
            }
            Command::RepayLoan { loan, .. } | Command::RunLoan { loan, .. } => {
                let amount = match event.command {
                    Command::RepayLoan { amount, .. } => Some(amount),
                    _ => None,
                };
                let result = self.loan_settlement(*loan, amount, event.timestamp)?;
                let l = &result.loan;
                self.prepare_loan_postings(
                    &mut plan,
                    &[
                        result.draw.into(),
                        l.terms.amount,
                        result.principal_paid,
                        result.interest_paid,
                        l.lender.0.into(),
                        l.terms.borrower.0.into(),
                    ],
                )?;
                plan.loan = Some(result);
            }
            Command::BuyTickets { .. } | Command::RunLotto { .. } => {
                let p = plan.lotto.as_ref().expect("prepared lotto");
                let (from, to, amount) = (p.from, p.to, p.amount);
                self.prepare_leg(&mut plan, from, to, amount, false)?;
            }
            _ => {}
        }
        let correction = match &event.command {
            Command::Reverse { transaction, .. } => {
                let original = self.original_payment(*transaction)?;
                Some((*transaction, original.amount, original.amount))
            }
            Command::Refund {
                transaction,
                amount,
                ..
            } => Some((
                *transaction,
                self.original_payment(*transaction)?.amount,
                *amount,
            )),
            Command::UnacceptOffer { offer, .. } => {
                let s = self.offer(*offer)?.settlement().ok_or(Error::Conflict)?;
                Some((s.transaction, s.original_amount, s.original_amount))
            }
            _ => None,
        };
        if let Some((original, original_amount, units)) = correction {
            if let Some(id) = self.original_payment(original)?.meta.gift_request {
                let amount = plan.legs.first().map_or(0, |leg| leg.amount);
                let out = call(56, &[self.gift_request(id)?.received, amount])?;
                plan.gift_refund = Some((id, out[2]));
            }
            let out = call(
                40,
                &[
                    original_amount,
                    self.ledger.refunded(original),
                    units,
                    event.sequence as i64,
                ],
            )?;
            plan.correction = Some(crate::ledger::Correction {
                original,
                original_amount,
                refunded: out[4],
                full: (out[5] != 0).then_some(out[5] as u64),
            });
            if out[5] != 0 {
                for (chunk, offers) in self.offers.chunks(16).enumerate() {
                    let mut rows = [0; 64];
                    rows[0] = original as i64;
                    rows[1] = offers.len() as i64;
                    for (index, offer) in offers.iter().enumerate() {
                        rows[2 + index * 2] = offer_phase(offer.phase);
                        rows[3 + index * 2] =
                            offer.settlement().map_or(0, |s| s.transaction as i64);
                    }
                    plan.reversed_offers |= (call(25, &rows)?[34] as u32) << (chunk * 16);
                }
            }
        }
        let mut totals = self.ledger.epochs[self.money_epoch as usize].flows;
        for index in 0..plan.legs.len() {
            use crate::domain::EconomicKind;
            let (kind, quote, lotto, reversal) = match &event.command {
                Command::ClassifiedTransfer { economic, .. } => {
                    (economic.kind, false, false, false)
                }
                Command::Buy { listing } => {
                    (self.listing(*listing)?.economic.kind, false, false, false)
                }
                Command::AcceptOffer { offer } => (
                    self.listing(self.offer(*offer)?.listing)?.economic.kind,
                    false,
                    false,
                    false,
                ),
                Command::UnacceptOffer { offer, .. } => (
                    self.offer(*offer)?
                        .settlement()
                        .ok_or(Error::Conflict)?
                        .economic
                        .kind,
                    false,
                    false,
                    true,
                ),
                Command::Reverse { transaction, .. } | Command::Refund { transaction, .. } => {
                    let tx = self.original_payment(*transaction)?;
                    (
                        tx.economic.kind,
                        tx.quote.is_some(),
                        tx.lotto.is_some(),
                        true,
                    )
                }
                Command::TakeQuote { .. } => (EconomicKind::Other, true, false, false),
                Command::AcceptLoan { .. } => (EconomicKind::LoanPrincipal, false, false, false),
                Command::RepayLoan { .. } | Command::RunLoan { .. } => {
                    let kind = plan.loan_postings[index].kind;
                    (kind, false, false, false)
                }
                Command::RunLotto { .. } => (
                    plan.lotto.as_ref().expect("prepared lotto").kind,
                    false,
                    true,
                    false,
                ),
                Command::BuyTickets { .. } => (EconomicKind::Other, false, true, false),
                Command::Commerce {
                    action: crate::commerce::Action::BuyArt { .. },
                } => (EconomicKind::Good, false, false, false),
                Command::Commerce {
                    action: crate::commerce::Action::Contribute { .. },
                } => (EconomicKind::Gift, false, false, false),
                _ => (EconomicKind::Other, false, false, false),
            };
            let leg = &mut plan.legs[index];
            totals = flow_totals(
                totals, leg.amount, leg.from, leg.to, leg.usd, kind, quote, lotto, reversal,
            )?;
            leg.flows = totals;
        }
        let listing = match &event.command {
            Command::Buy { listing } => Some(self.listing(*listing)?),
            Command::AcceptOffer { offer } => Some(self.listing(self.offer(*offer)?.listing)?),
            _ => None,
        };
        let kind = match &event.command {
            Command::ClassifiedTransfer { economic, .. } => economic.kind,
            _ => listing.map_or(crate::domain::EconomicKind::Other, |l| l.economic.kind),
        };
        let leg = plan.legs.first();
        let out = call(
            46,
            &[
                correction.is_some().into(),
                plan.correction
                    .as_ref()
                    .is_some_and(|c| c.full.is_some())
                    .into(),
                leg.is_some_and(|l| l.usd).into(),
                leg.map_or(0, |l| l.amount),
                matches!(
                    event.command,
                    Command::AcceptLoan { .. }
                        | Command::RepayLoan { .. }
                        | Command::RunLoan { .. }
                )
                .into(),
                matches!(
                    event.command,
                    Command::BuyTickets { .. } | Command::RunLotto { .. }
                )
                .into(),
                matches!(event.command, Command::TakeQuote { .. }).into(),
                matches!(
                    event.command,
                    Command::Commerce {
                        action: crate::commerce::Action::BuyArt { .. }
                    }
                )
                .into(),
                leg.map_or(0, |l| l.from.0.into()),
                listing.is_some().into(),
                physical_kind(kind),
                listing.is_some_and(|l| l.details.kind == "currency").into(),
                listing.is_some_and(|l| l.details.kind == "service").into(),
            ],
        )?;
        match out[13] {
            1 => {
                let kind = match out[14] {
                    0 => crate::fulfillment::Kind::Work,
                    1 => crate::fulfillment::Kind::Goods,
                    2 => crate::fulfillment::Kind::Cash,
                    _ => return Err(Error::Unavailable),
                };
                let recycle = if self.fulfillments.len() == crate::fulfillment::CAPACITY {
                    Some(self.fulfillment_recycle_index()?.ok_or(Error::Capacity)?)
                } else {
                    None
                };
                plan.new_fulfillment = Some((kind, fulfillment_status(out[15])?, recycle));
            }
            2 => {
                let original = correction.expect("prepared correction").0;
                plan.reversed_fulfillment = self
                    .fulfillments
                    .iter()
                    .position(|f| f.transaction == original)
                    .map(|index| fulfillment_status(out[15]).map(|status| (index, status)))
                    .transpose()?;
            }
            _ => {}
        }
        *self.prepared = plan;
        Ok(())
    }

    pub(crate) fn prepared_cash(&self) -> bool {
        self.prepared.consumed < self.prepared.legs.len()
    }

    pub(crate) fn apply_balances(&mut self, tx: &Transaction) {
        if !self.prepared_cash() {
            assert_eq!(tx.amount, 0, "empty prepared cash plan");
            return;
        }
        let leg = &self.prepared.legs[self.prepared.consumed];
        assert_eq!(
            (leg.from, leg.to, leg.amount, leg.usd),
            (tx.from, tx.to, tx.amount, tx.usd),
            "prepared posting mismatch"
        );
        let balances = leg.balances;
        self.credit_blocked = leg.credit_blocked;
        self.prepared.consumed += 1;
        for (id, balance) in [(tx.from, balances.debit), (tx.to, balances.credit)] {
            if id == MemberId(0) {
                if tx.usd {
                    self.usd_issuance_balance = balance;
                } else {
                    self.issuance_balance = balance;
                }
            } else if id == crate::lotto::ESCROW {
                self.lotto_escrow = balance;
            } else {
                let m = self
                    .members
                    .iter_mut()
                    .find(|m| m.id == id)
                    .expect("prepared member");
                if tx.usd {
                    m.usd_cents = balance;
                } else {
                    m.balance = balance;
                }
            }
        }
    }

    pub(crate) fn prepared_amount(&self, offset: usize) -> i64 {
        self.prepared.legs[self.prepared.consumed + offset].amount
    }

    pub(crate) fn prepared_flows(&self) -> [i128; crate::ledger::FLOW_COUNT] {
        self.prepared.legs[self.prepared.consumed].flows
    }

    pub(crate) fn finish_bank_plan(&self) {
        assert!(self.prepared.audit.is_none(), "prepared audit applied");
        assert!(
            self.prepared.identity.is_none(),
            "prepared identity applied"
        );
        assert_eq!(
            self.prepared.consumed,
            self.prepared.legs.len(),
            "all prepared cash legs applied"
        );
        assert!(self.prepared.loan.is_none(), "prepared loan applied");
        assert!(
            self.prepared.loan_postings.is_empty(),
            "prepared loan postings applied"
        );
        assert!(
            self.prepared.correction_policy.is_none(),
            "prepared correction policy applied"
        );
        assert!(self.prepared.lotto.is_none(), "prepared lotto applied");
        assert!(self.prepared.reform.is_none(), "prepared reform applied");
        assert!(
            self.prepared.loan_policy.is_none(),
            "prepared loan policy applied"
        );
        assert!(self.prepared.offer.is_none(), "prepared offer applied");
        assert!(self.prepared.listing.is_none(), "prepared listing applied");
        assert!(self.prepared.quote.is_none(), "prepared quote applied");
        assert!(self.prepared.gift.is_none(), "prepared gift applied");
        assert!(self.prepared.art.is_none(), "prepared art applied");
        assert!(
            self.prepared.gift_refund.is_none(),
            "prepared gift refund applied"
        );
        assert!(
            self.prepared.new_fulfillment.is_none(),
            "prepared obligation applied"
        );
        assert!(
            self.prepared.reversed_fulfillment.is_none(),
            "prepared obligation reversal applied"
        );
        assert!(
            self.prepared.correction.is_none(),
            "prepared correction applied"
        );
    }
}

fn fulfillment_status(status: i64) -> Result<crate::fulfillment::Status, Error> {
    use crate::fulfillment::Status;
    match status {
        0 => Ok(Status::Todo),
        1 => Ok(Status::Done),
        2 => Ok(Status::Disputed),
        3 => Ok(Status::Reversed),
        _ => Err(Error::Unavailable),
    }
}

pub(crate) fn fulfillment(
    f: &crate::fulfillment::Fulfillment,
    actor: MemberId,
    action: crate::fulfillment::Action,
    reason: &str,
) -> Result<crate::fulfillment::Status, Error> {
    use crate::fulfillment::{Action, Status};
    let status = match f.status {
        Status::Todo => 0,
        Status::Done => 1,
        Status::Disputed => 2,
        Status::Reversed => 3,
    };
    let action = match action {
        Action::Complete => 0,
        Action::Dispute => 1,
        Action::WithdrawDispute => 2,
    };
    let out = call(
        20,
        &[
            status,
            action,
            actor.0.into(),
            f.provider.0.into(),
            f.recipient.0.into(),
            reason.trim().is_empty().into(),
            reason.chars().any(char::is_control).into(),
        ],
    )?;
    fulfillment_status(out[7])
}

fn economic_tag(kind: crate::domain::EconomicKind) -> i64 {
    use crate::domain::EconomicKind::*;
    match kind {
        Other => 0,
        Labor => 1,
        Good => 2,
        LoanPrincipal => 3,
        Interest => 4,
        Gift => 5,
    }
}
impl State {
    pub(crate) fn transfer_policy(&self, actor: MemberId, command: &Command) -> Result<(), Error> {
        let (to, amount, memo, economic) = match command {
            Command::Transfer { to, amount, memo } => (*to, *amount, memo, None),
            Command::ClassifiedTransfer {
                to,
                amount,
                memo,
                economic,
            } => (*to, *amount, memo, Some(economic)),
            _ => return Err(Error::InvalidInput),
        };
        let source = self.member(actor).ok();
        let target = self.member(to).ok();
        let thing = economic.and_then(|e| self.thing(e.thing).ok());
        policy(
            43,
            &[
                actor.0.into(),
                to.0.into(),
                amount,
                0,
                0,
                source.is_some().into(),
                source.is_some_and(|m| m.disabled).into(),
                target.is_some().into(),
                target.is_some_and(|m| m.disabled).into(),
                self.bank_balance(actor, false),
                self.bank_balance(to, false),
                0,
                0,
                economic.is_some().into(),
                target
                    .is_some_and(|m| m.role == crate::domain::Role::Nana)
                    .into(),
                memo.trim().is_empty().into(),
                memo.chars().any(char::is_control).into(),
                economic.map_or(0, |e| e.quantity_milli.into()),
                economic.map_or(0, |e| economic_tag(e.kind)),
                economic.map_or(0, |e| e.unit as i64),
                economic.is_some_and(|e| e.thing != 0).into(),
                thing.is_some().into(),
                thing.map_or(0, |t| economic_tag(t.kind)),
                thing.map_or(0, |t| t.unit as i64),
            ],
        )
    }
    pub(crate) fn historical_amount(&self, tx: &Transaction, units: i64) -> Result<i64, Error> {
        let mut frame = [0; 37];
        frame[..5].copy_from_slice(&[
            units,
            tx.usd.into(),
            tx.meta.epoch as i64,
            self.ledger.epochs.len() as i64,
            crate::domain::MAX_AMOUNT,
        ]);
        for (out, epoch) in frame[5..].iter_mut().zip(&self.ledger.epochs) {
            *out = epoch.exponent.into();
        }
        Ok(call(42, &frame)?[37])
    }
}
