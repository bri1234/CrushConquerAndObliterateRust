//! Player-facing explanations shared by the sidebar, shortcuts and cursor.
use cco_core::{Faction, PlacementError, Product, ProductionBlockReason};

/// Preserve the existing short labels for the two starter sites and lab unlocks.
pub(super) fn production_message(reason: ProductionBlockReason) -> &'static str {
    use ProductionBlockReason::*;
    match reason {
        UnavailableForFaction(Faction::Relay) => "Unavailable for Relay",
        UnavailableForFaction(_) => "Unavailable for this faction",
        AlreadyResearched => "Already researched",
        ResearchQueued => "Research already queued",
        SiteAlreadyOrdered => "Site already ordered",
        MissingPrerequisite(item) => match item {
            Product::Converter => "Build site 1 first",
            Product::Factory => "Build site 2 first",
            Product::Turbine => "Build a turbine first",
            Product::Depot => "Build a depot first",
            Product::Research(cco_core::Upgrade::Refining) => "Research refining first",
            Product::Lab => "Build a lab first",
            Product::MacroFactory => "Build a macro factory",
            _ => "Prerequisite missing",
        },
        QueueFull => "Production queue full",
        InsufficientCredits => "Insufficient credits",
    }
}

/// A valid footprint can still fail the production checks at confirmation time.
pub(crate) fn placement_message(error: PlacementError) -> String {
    match error {
        PlacementError::Unavailable(reason) => production_message(reason).into(),
        other => other.to_string(),
    }
}
