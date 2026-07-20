//! `ComplianceField` — structured compliance resolver with forward-only ratchet gate.
//!
//! Per P2-T10 (anti-churn note): compliance lives as a `MaskField` in `-write`
//! (Part E fork 4).  The ratchet gate is enforced HERE, NOT in the AST `apply`.
//! No `Patch::ComplianceEdit` variant is added to `manager-core`.
//!
//! The forward-only ratchet rule: a rule that is currently `certified` in an
//! existing `ComplianceBlock` MUST NOT be moved to `pending` or `waived` via a
//! mask operation.  Upgrading from `pending` to `certified` is always allowed.

use async_graphql::{Enum, InputObject};
use mast_manager_core::patch::{ComplianceAttr, ComplianceBlock, MspecCert, RuleId, SpecFile};

use crate::mask::field::{GateError, MaskField};

/// The action to apply to a compliance block: certify a set of rules, or
/// mark rules as pending.  Waive is intentionally NOT surfaced in the mask
/// resolver (it requires a justification string — a future extension, P2+).
///
/// Exposed as a GraphQL `Enum` so the wire encodes the action as a string.
#[derive(Clone, Debug, Enum, Copy, PartialEq, Eq)]
pub enum CertActionKind {
    /// Upgrade listed rule IDs to `certified` in the block.
    CertifyRules,
    /// Move listed rule IDs to `pending` in the block.
    ///
    /// This is REJECTED if any of the listed IDs is already `certified` in the
    /// existing block (forward-only ratchet).
    PendingRules,
    /// Replace the entire block with `MspecCert::All` (certified: yes shorthand).
    CertifyAll,
}

/// Wire input for one compliance block mutation.
///
/// `constitution` names the constitution spec ID; `kind` is the action to
/// perform; `rule_ids` is the list of rule IDs the action targets (ignored for
/// `CertifyAll`).  The resolver upserts into `sf.compliance` (creates if absent).
#[derive(Clone, Debug, InputObject)]
pub struct ComplianceWire {
    /// Constitution spec ID (e.g. `"gov-constitution"`).
    pub constitution: String,
    /// The kind of compliance action.
    pub kind: CertActionKind,
    /// Rule IDs targeted by the action (ignored when `kind` is `CertifyAll`).
    #[graphql(default)]
    pub rule_ids: Vec<u32>,
}

/// Internal representation built from a `ComplianceWire` for the resolver logic.
#[derive(Clone, Debug)]
pub enum CertAction {
    CertifyRules(Vec<u32>),
    PendingRules(Vec<u32>),
    CertifyAll,
}

impl From<ComplianceWire> for (String, CertAction) {
    fn from(w: ComplianceWire) -> Self {
        let action = match w.kind {
            CertActionKind::CertifyRules => CertAction::CertifyRules(w.rule_ids),
            CertActionKind::PendingRules => CertAction::PendingRules(w.rule_ids),
            CertActionKind::CertifyAll => CertAction::CertifyAll,
        };
        (w.constitution, action)
    }
}

/// Compliance resolver.  Enforces the forward-only ratchet: a certified rule
/// must not be downgraded to pending.
///
/// Implements `MaskField<SpecFile>` with `Wire = Vec<ComplianceWire>`.
pub struct ComplianceField;

impl MaskField<SpecFile> for ComplianceField {
    type Wire = Vec<ComplianceWire>;

    fn apply(&self, sf: &mut SpecFile, ops: Vec<ComplianceWire>) -> Result<(), GateError> {
        for op in ops {
            let (constitution, action) = <(String, CertAction)>::from(op);
            apply_one(sf, constitution, action)?;
        }
        Ok(())
    }
}

/// Apply a single compliance action to the spec's compliance list.
fn apply_one(sf: &mut SpecFile, constitution: String, action: CertAction) -> Result<(), GateError> {
    // Find the existing block for this constitution, if any.
    let existing = sf
        .compliance
        .iter()
        .find(|b| b.constitution == constitution)
        .cloned();

    match action {
        CertAction::CertifyAll => {
            // Replace (or create) the block with MspecCert::All.
            // Ratchet check: if an existing block has per-rule pending/waived, upgrading
            // to All is always a forward move (All is the most certified state).
            upsert_block(
                sf,
                ComplianceBlock {
                    constitution,
                    attr: ComplianceAttr::MspecCertification(MspecCert::All),
                    pos: Default::default(),
                },
            );
        }

        CertAction::CertifyRules(ids) => {
            // Build the updated block: merge certified IDs into existing state.
            let new_block = build_certify_block(&constitution, &existing, ids)?;
            upsert_block(sf, new_block);
        }

        CertAction::PendingRules(ids) => {
            // Forward-only ratchet: reject if any requested ID is currently certified.
            if let Some(ref block) = existing {
                check_no_downgrade(&ids, &block.attr, &constitution)?;
            }
            let new_block = build_pending_block(&constitution, &existing, ids);
            upsert_block(sf, new_block);
        }
    }

    Ok(())
}

/// Check that none of the requested `ids` is currently in the `certified` set
/// of the existing block's `MspecCertification` attribute.
///
/// Returns `Err(GateError::Compliance)` if any downgrade is detected.
fn check_no_downgrade(
    ids: &[u32],
    existing_attr: &ComplianceAttr,
    constitution: &str,
) -> Result<(), GateError> {
    let certified_ids: Vec<u32> = match existing_attr {
        ComplianceAttr::MspecCertification(MspecCert::All) => {
            // CertifyAll means every rule is certified — any pending request is a downgrade.
            return Err(GateError::Compliance(format!(
                "reverse ratchet rejected: constitution {constitution:?} is certified: yes \
                 (all rules certified); cannot move rules back to pending"
            )));
        }
        ComplianceAttr::MspecCertification(MspecCert::PerRule { certified, .. }) => {
            certified.iter().map(|r| r.get()).collect()
        }
        ComplianceAttr::MarchEnforcement { certified, .. } => {
            certified.iter().map(|r| r.get()).collect()
        }
    };

    for id in ids {
        if certified_ids.contains(id) {
            return Err(GateError::Compliance(format!(
                "reverse ratchet rejected: R{id} is already certified in constitution \
                 {constitution:?} and cannot be downgraded to pending"
            )));
        }
    }
    Ok(())
}

/// Build an updated block where the given `ids` are moved to `certified`,
/// removing them from `pending` in the existing block (if any).
fn build_certify_block(
    constitution: &str,
    existing: &Option<ComplianceBlock>,
    ids: Vec<u32>,
) -> Result<ComplianceBlock, GateError> {
    let (mut certified, mut pending, waived) = extract_per_rule(existing);

    // Move the requested IDs into certified, removing from pending.
    for id in &ids {
        let rid = RuleId::new(*id);
        pending.retain(|r| r != &rid);
        if !certified.contains(&rid) {
            certified.push(rid);
        }
    }

    Ok(ComplianceBlock {
        constitution: constitution.to_string(),
        attr: ComplianceAttr::MspecCertification(MspecCert::PerRule {
            certified,
            pending,
            waived,
        }),
        pos: Default::default(),
    })
}

/// Build an updated block where the given `ids` are in `pending`,
/// removing them from `certified` in the existing block (if any).
///
/// Note: callers MUST check the ratchet before calling this.
fn build_pending_block(
    constitution: &str,
    existing: &Option<ComplianceBlock>,
    ids: Vec<u32>,
) -> ComplianceBlock {
    let (mut certified, mut pending, waived) = extract_per_rule(existing);

    for id in &ids {
        let rid = RuleId::new(*id);
        certified.retain(|r| r != &rid);
        if !pending.contains(&rid) {
            pending.push(rid);
        }
    }

    ComplianceBlock {
        constitution: constitution.to_string(),
        attr: ComplianceAttr::MspecCertification(MspecCert::PerRule {
            certified,
            pending,
            waived,
        }),
        pos: Default::default(),
    }
}

/// Extract the (certified, pending, waived) lists from the existing block,
/// or return empty vecs if absent or if it's a MarchEnforcement block.
fn extract_per_rule(
    existing: &Option<ComplianceBlock>,
) -> (Vec<RuleId>, Vec<RuleId>, Vec<(RuleId, String)>) {
    match existing {
        None => (Vec::new(), Vec::new(), Vec::new()),
        Some(block) => match &block.attr {
            ComplianceAttr::MspecCertification(MspecCert::PerRule {
                certified,
                pending,
                waived,
            }) => (certified.clone(), pending.clone(), waived.clone()),
            ComplianceAttr::MspecCertification(MspecCert::All) => {
                // Already All — callers should not reach here for certify ops.
                (Vec::new(), Vec::new(), Vec::new())
            }
            ComplianceAttr::MarchEnforcement {
                certified,
                pending,
                waived,
                ..
            } => (certified.clone(), pending.clone(), waived.clone()),
        },
    }
}

/// Upsert a `ComplianceBlock` into the spec: replace in place if an entry for
/// `block.constitution` already exists, otherwise append.
fn upsert_block(sf: &mut SpecFile, block: ComplianceBlock) {
    if let Some(slot) = sf
        .compliance
        .iter_mut()
        .find(|b| b.constitution == block.constitution)
    {
        *slot = block;
    } else {
        sf.compliance.push(block);
    }
}
