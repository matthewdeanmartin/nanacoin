//! Offers: phases, projections and plans.
use super::*;

pub(crate) fn offer_phase(phase: crate::offers::OfferPhase) -> i64 {
    use crate::offers::OfferPhase;
    match phase {
        OfferPhase::Open => 0,
        OfferPhase::Accepted(_) => 1,
        OfferPhase::Declined => 2,
        OfferPhase::Withdrawn => 3,
        OfferPhase::Reversed(_) => 4,
    }
}

pub(crate) fn offer_projection(
    offer: &crate::offers::Offer,
    now: u64,
    viewer: Option<&crate::domain::Member>,
) -> [i64; 64] {
    offer_projection_with_listing(offer, now, viewer, None)
}

pub(super) fn offer_projection_with_listing(
    offer: &crate::offers::Offer,
    now: u64,
    viewer: Option<&crate::domain::Member>,
    listing_active: Option<bool>,
) -> [i64; 64] {
    call(
        21,
        &[
            offer_phase(offer.phase),
            i64::try_from(now).unwrap_or(i64::MAX),
            offer.settlement().map_or(0, |s| s.settles_at as i64),
            viewer.map_or(0, |m| m.id.0.into()),
            viewer
                .is_some_and(|m| m.role == crate::domain::Role::Nana)
                .into(),
            viewer.is_some_and(|m| m.disabled).into(),
            offer.owner.0.into(),
            offer.offerer.0.into(),
            0,
            0,
            0,
            0,
            0,
            listing_active.map_or(-1, i64::from),
        ],
    )
    .expect("valid offer projection ABI")
}

pub(crate) fn offer_view_status(
    state: &State,
    offer: &crate::offers::Offer,
    now: u64,
) -> &'static str {
    let active = state
        .listing(offer.listing)
        .is_ok_and(|l| l.status == crate::domain::ListingStatus::Active);
    match offer_projection_with_listing(offer, now, None, Some(active))[8] {
        0 => "OPEN",
        1 => "ACCEPTED",
        2 => "DECLINED",
        3 => "WITHDRAWN",
        4 => "REVERSED",
        5 => "SETTLED",
        6 => "NOT_SELECTED",
        _ => unreachable!("valid projected offer status"),
    }
}

pub(crate) fn offer_profile_selected(
    state: &State,
    offer: &crate::offers::Offer,
    subject: MemberId,
    now: u64,
) -> bool {
    let active = state
        .listing(offer.listing)
        .is_ok_and(|l| l.status == crate::domain::ListingStatus::Active);
    let status = offer_projection_with_listing(offer, now, None, Some(active))[8];
    call(62, &[4, offer.offerer.0.into(), subject.0.into(), status])
        .expect("valid offer profile ABI")[16]
        != 0
}

#[derive(Debug)]
pub(crate) struct OfferPlan {
    pub phase: i64,
    pub payer: MemberId,
    pub payee: MemberId,
    pub settles_at: u64,
    pub mutate_listing: bool,
    pub recycle: Option<usize>,
}

impl OfferPlan {
    pub(crate) fn phase(
        &self,
        settlement: Option<crate::offers::Settlement>,
    ) -> crate::offers::OfferPhase {
        use crate::offers::OfferPhase;
        match self.phase {
            0 => OfferPhase::Open,
            1 => OfferPhase::Accepted(settlement.expect("prepared accepted settlement")),
            2 => OfferPhase::Declined,
            3 => OfferPhase::Withdrawn,
            4 => OfferPhase::Reversed(settlement.expect("prepared reversed settlement")),
            _ => unreachable!("prepared offer phase"),
        }
    }
}

impl State {
    pub(crate) fn offer_plan(
        &self,
        actor: MemberId,
        command: &Command,
        now: u64,
    ) -> Result<OfferPlan, Error> {
        use crate::domain::{EconomicKind, ListingStatus, MemberKind, Role};
        let (action, listing_id, offer_id, amount, text_control) = match command {
            Command::MakeOffer {
                listing,
                amount,
                message,
            } => (
                0,
                Some(*listing),
                None,
                *amount,
                message.chars().any(char::is_control),
            ),
            Command::AcceptOffer { offer } => (1, None, Some(*offer), 0, false),
            Command::UnacceptOffer { offer, reason } => (
                2,
                None,
                Some(*offer),
                0,
                reason.chars().any(char::is_control),
            ),
            Command::DeclineOffer { offer } => (3, None, Some(*offer), 0, false),
            Command::WithdrawOffer { offer } => (4, None, Some(*offer), 0, false),
            _ => return Err(Error::InvalidInput),
        };
        let offer = offer_id.and_then(|id| self.offer(id).ok());
        let listing = listing_id
            .or_else(|| offer.map(|o| o.listing))
            .and_then(|id| self.listing(id).ok());
        let settlement = offer.and_then(|o| o.settlement());
        let parties =
            offer.and_then(|o| self.member(o.owner).ok().zip(self.member(o.offerer).ok()));
        let disabled = match parties {
            Some((a, b)) => (a.disabled || b.disabled).into(),
            None => -1,
        };
        let full = self.offers.is_full();
        let recyclable = action == 0 && full && self.offers.iter().any(|o| o.recyclable(now));
        // Slots 1-29 are scalar facts and optional-record tags. COBOL owns
        // permission/status/deadline decisions; Rust resolves records and UTF-8.
        let out = call(
            22,
            &[
                action,
                i64::try_from(now).unwrap_or(i64::MAX),
                actor.0.into(),
                self.admin(actor).is_ok().into(),
                amount,
                text_control.into(),
                listing.is_some().into(),
                listing
                    .is_some_and(|l| l.status == ListingStatus::Active)
                    .into(),
                listing
                    .is_some_and(|l| l.status == ListingStatus::Sold)
                    .into(),
                listing.map_or(0, |l| l.owner.0.into()),
                listing.is_some_and(|l| l.side == Side::Buy).into(),
                listing.is_some_and(|l| l.is_good_deed()).into(),
                listing
                    .is_some_and(|l| l.economic.kind == EconomicKind::Labor)
                    .into(),
                offer
                    .map(|o| o.owner)
                    .and_then(|id| self.member(id).ok())
                    .is_some_and(|m| m.role == Role::Nana)
                    .into(),
                self.member(actor)
                    .is_ok_and(|m| m.kind == MemberKind::Bot)
                    .into(),
                full.into(),
                recyclable.into(),
                offer.is_some().into(),
                offer.map_or(-1, |o| offer_phase(o.phase)),
                offer.map_or(0, |o| o.owner.0.into()),
                offer.map_or(0, |o| o.offerer.0.into()),
                disabled,
                settlement.map_or(0, |s| s.settles_at as i64),
                settlement.map_or(0, |s| s.payer.0.into()),
                settlement.map_or(0, |s| s.payee.0.into()),
                i64::try_from(self.offer_settles_after).unwrap_or(i64::MAX),
                settlement
                    .is_none_or(|s| self.correction_room(s.transaction).is_ok())
                    .into(),
                settlement.map_or(0, |s| self.ledger.refunded(s.transaction)),
                settlement
                    .is_some_and(|s| self.ledger.reversed_by(s.transaction).is_some())
                    .into(),
                offer
                    .and_then(|o| self.member(o.offerer).ok())
                    .is_some_and(|m| m.role == Role::Nana)
                    .into(),
            ],
        )?;
        let payer = MemberId(out[31] as u8);
        let payee = MemberId(out[32] as u8);
        if action == 1 || action == 2 {
            self.validate_posting(
                payer,
                payee,
                offer.expect("validated offer exists").amount,
                action == 2,
            )?;
            if out[34] != 0 {
                return Err(Error::Overflow);
            }
        }
        let recycle = if action == 0 && full {
            let mut candidates = [0; 64];
            for index in 0..32 {
                candidates[index * 2] = -1;
            }
            for (index, o) in self.offers.iter().enumerate() {
                if o.recyclable(now) {
                    candidates[index * 2] = o.updated_at as i64;
                    candidates[index * 2 + 1] = o.id.0 as i64;
                }
            }
            let index = call(24, &candidates)?[0];
            Some(usize::try_from(index).map_err(|_| Error::Capacity)?)
        } else {
            None
        };
        Ok(OfferPlan {
            phase: out[30],
            payer,
            payee,
            settles_at: out[33] as u64,
            mutate_listing: out[35] != 0,
            recycle,
        })
    }
}
