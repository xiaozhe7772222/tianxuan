//! Process-local approval memory. This is not a complete execution policy:
//! a miss never implies permission, and a hit never overrides a PLAN block.
use crate::approval::{args_hash, Claim, Request, Session, State};
use crate::task::is_blank;
use crate::tool::Tool;
use std::collections::{HashMap, VecDeque};

pub const MAX_GRANTS_PER_SESSION: usize = 64;

fn eligible(session: &str, workspace: &str, name: &str, risk: &str) -> bool {
    !is_blank(session)
        && !is_blank(workspace)
        && matches!(
            name,
            "write" | "edit" | "base" | "process" | "download" | "build_script"
        )
        && risk == "normal"
}

/// Same eligibility as the UI checkbox. UI must separately check expiry
/// (including on submit); this function alone grants nothing.
pub fn can_remember(row: Request<'_>) -> bool {
    row.status == State::Pending.id()
        && !is_blank(row.args_hash)
        && eligible(row.session_id, row.workspace, row.tool_name, row.risk_level)
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Consent {
    #[default]
    Once,
    ForSession,
}

/// A host fact, not model input. MarkedSuccess requires both toolSettled
/// to have committed the result and the final approval mark to have completed.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Settlement {
    Uncommitted,
    ResultOnly,
    MarkedFailure,
    MarkedSuccess,
}

#[derive(Clone, Copy)]
pub struct Call<'a> {
    pub session_id: &'a str,
    pub workspace: &'a str,
    pub tool: Tool,
    /// Preserve the original name, even after legacy alias/fallback mapping.
    pub raw_name: Option<&'a str>,
    pub risk_level: &'a str,
    /// Exact UTF-8 from Kotlin JsonObject.toString(), not provider input text.
    pub arguments_json: &'a str,
}

#[derive(Clone, Copy)]
pub struct Gates<'a> {
    pub session: Option<Session<'a>>,
    pub blocked_by_plan: bool,
    pub policy_requires_approval: bool,
    pub allow_approval_request: bool,
}

#[derive(PartialEq, Eq)]
struct Scope {
    workspace: String,
    tool: String,
    risk: String,
    digest: String,
}

/// Keep one per process. Shared users must serialize mutations (e.g. Mutex).
/// No raw arguments, persistence, Debug, cloning or enumeration API.
#[derive(Default)]
pub struct SessionGrants {
    sessions: HashMap<String, VecDeque<Scope>>,
}

impl SessionGrants {
    /// Consume the original approved request after the host's durable writes.
    /// This pure component does not authenticate host events or perform writes.
    #[must_use]
    pub fn record_after_settlement(
        &mut self,
        claim: Claim<'_>,
        consent: Consent,
        settlement: Settlement,
        now_ms: i64,
    ) -> bool {
        if consent != Consent::ForSession || settlement != Settlement::MarkedSuccess {
            return false;
        }
        let Some(row) = claim.into_grant_candidate() else {
            return false;
        };
        if !can_remember(row)
            || row.expires_at <= now_ms
            || row.args_hash != args_hash(row.arguments_json)
        {
            return false;
        }
        let entry = Scope {
            workspace: row.workspace.to_owned(),
            tool: row.tool_name.to_owned(),
            risk: row.risk_level.to_owned(),
            digest: row.args_hash.to_owned(),
        };
        let scopes = self.sessions.entry(row.session_id.to_owned()).or_default();
        if let Some(index) = scopes.iter().position(|scope| scope == &entry) {
            scopes.remove(index);
        }
        scopes.push_back(entry);
        if scopes.len() > MAX_GRANTS_PER_SESSION {
            scopes.pop_front();
        }
        true
    }

    /// Inputs must reflect a fresh policy decision and current session lookup.
    /// A read does not refresh insertion order or extend any pending approval.
    #[must_use]
    pub fn granted_by_session(&self, call: Call<'_>, gates: Gates<'_>) -> bool {
        if gates.blocked_by_plan || !gates.policy_requires_approval || !gates.allow_approval_request
        {
            return false;
        }
        let Some(session) = gates.session else {
            return false;
        };
        let tool = call.tool.api_name();
        if session.id != call.session_id
            || session.workspace != Some(call.workspace)
            || call.raw_name.is_some_and(|raw| raw != tool)
            || !eligible(call.session_id, call.workspace, tool, call.risk_level)
        {
            return false;
        }
        let Some(scopes) = self.sessions.get(call.session_id) else {
            return false;
        };
        let digest = args_hash(call.arguments_json);
        scopes.iter().any(|scope| {
            scope.workspace == call.workspace
                && scope.tool == tool
                && scope.risk == call.risk_level
                && scope.digest == digest
        })
    }

    pub fn revoke_session(&mut self, id: &str) {
        self.sessions.remove(id);
    }
}
