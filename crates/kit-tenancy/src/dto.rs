//! Inertia page props and TypeScript DTOs for the tenancy module.

use std::fmt;
use std::fs;
use std::path::Path;
use std::str::FromStr;

use kit_core::exports::ExportError;
use kit_core::i18n::IsoDateTime;
use kit_core::inertia::InertiaPage;
use kit_core::tenancy::{AccountId, AccountKind, AccountMode, AccountRole, UserId};
use serde::{Deserialize, Serialize};
use ts_rs::{Config, TS};
use uuid::Uuid;

/// A membership identifier (UUIDv7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct MembershipId(pub Uuid);

// Hand-written rather than derived: `#[derive(TS)]` cannot parse
// `#[serde(transparent)]`, and the `#[ts(type = "string")]` fallback costs a
// `ts-rs` parse warning at build time.
impl TS for MembershipId {
    type WithoutGenerics = Self;
    type OptionInnerType = Self;

    fn name(_: &ts_rs::Config) -> String {
        String::from("string")
    }

    fn inline(cfg: &ts_rs::Config) -> String {
        <Self as TS>::name(cfg)
    }
}

impl MembershipId {
    /// Generate a fresh UUIDv7 membership identifier.
    #[must_use]
    pub fn new() -> Self {
        Self(Uuid::now_v7())
    }

    /// Wrap an existing UUID.
    #[must_use]
    pub const fn from_uuid(value: Uuid) -> Self {
        Self(value)
    }

    /// The underlying UUID.
    #[must_use]
    pub const fn as_uuid(&self) -> Uuid {
        self.0
    }

    /// Parse a UUID string into a membership identifier.
    ///
    /// # Errors
    ///
    /// Returns the `uuid` parse error when `value` is not a valid UUID.
    pub fn parse(value: &str) -> Result<Self, uuid::Error> {
        value.parse::<Uuid>().map(Self)
    }
}

impl Default for MembershipId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for MembershipId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl FromStr for MembershipId {
    type Err = uuid::Error;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

impl From<Uuid> for MembershipId {
    fn from(value: Uuid) -> Self {
        Self(value)
    }
}

impl From<MembershipId> for Uuid {
    fn from(value: MembershipId) -> Self {
        value.0
    }
}

/// An invitation identifier (UUIDv7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct InvitationId(pub Uuid);

// Hand-written for the same reason as [`MembershipId`]: no `ts-rs` parse warning.
impl TS for InvitationId {
    type WithoutGenerics = Self;
    type OptionInnerType = Self;

    fn name(_: &ts_rs::Config) -> String {
        String::from("string")
    }

    fn inline(cfg: &ts_rs::Config) -> String {
        <Self as TS>::name(cfg)
    }
}

impl InvitationId {
    /// Generate a fresh UUIDv7 invitation identifier.
    #[must_use]
    pub fn new() -> Self {
        Self(Uuid::now_v7())
    }

    /// Wrap an existing UUID.
    #[must_use]
    pub const fn from_uuid(value: Uuid) -> Self {
        Self(value)
    }

    /// The underlying UUID.
    #[must_use]
    pub const fn as_uuid(&self) -> Uuid {
        self.0
    }

    /// Parse a UUID string into an invitation identifier.
    ///
    /// # Errors
    ///
    /// Returns the `uuid` parse error when `value` is not a valid UUID.
    pub fn parse(value: &str) -> Result<Self, uuid::Error> {
        value.parse::<Uuid>().map(Self)
    }
}

impl Default for InvitationId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for InvitationId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl FromStr for InvitationId {
    type Err = uuid::Error;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

impl From<Uuid> for InvitationId {
    fn from(value: Uuid) -> Self {
        Self(value)
    }
}

impl From<InvitationId> for Uuid {
    fn from(value: InvitationId) -> Self {
        value.0
    }
}

/// An account summary as listed in the account switcher and settings pages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "AccountSummaryDto.ts")]
pub struct AccountSummaryDto {
    /// Account identifier.
    pub id: AccountId,
    /// Personal or organization account.
    pub kind: AccountKind,
    /// Display name.
    pub name: String,
    /// URL slug.
    pub slug: String,
    /// User that owns the account.
    pub owner_user_id: UserId,
    /// Role of the current actor in this account.
    pub role: AccountRole,
    /// Number of accepted members.
    pub member_count: u32,
    /// When the account was created.
    pub created_at: IsoDateTime,
}

/// One accepted member of an account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "MemberDto.ts")]
pub struct MemberDto {
    /// Membership row identifier.
    pub id: MembershipId,
    /// Member user identifier.
    pub user_id: UserId,
    /// Member display name.
    pub name: String,
    /// Member e-mail address.
    pub email: String,
    /// Member role in the account.
    pub role: AccountRole,
    /// When the member joined the account.
    pub joined_at: IsoDateTime,
}

/// A pending or resolved invitation. The token hash is never exposed to the
/// frontend.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "InvitationDto.ts")]
pub struct InvitationDto {
    /// Invitation identifier.
    pub id: InvitationId,
    /// Account the invitation targets.
    pub account_id: AccountId,
    /// Invited e-mail address.
    pub email: String,
    /// Role the invitee receives on acceptance.
    pub role: AccountRole,
    /// When the invitation expires.
    pub expires_at: IsoDateTime,
    /// When the invitation was accepted, if it was.
    pub accepted_at: Option<IsoDateTime>,
    /// When the invitation was revoked, if it was.
    pub revoked_at: Option<IsoDateTime>,
    /// When the invitation was created.
    pub created_at: IsoDateTime,
}

/// Props for the `Tenancy/AccountSettings` Inertia page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "AccountSettingsPageProps.ts")]
pub struct AccountSettingsPageProps {
    /// The account being configured.
    pub account: AccountSummaryDto,
    /// Which account shapes the application allows.
    pub account_mode: AccountMode,
    /// Whether the actor may update the account.
    pub can_update: bool,
    /// Whether the actor may delete the account.
    pub can_delete: bool,
}

impl InertiaPage for AccountSettingsPageProps {
    const COMPONENT: &'static str = "Tenancy/AccountSettings";
}

/// Props for the `Tenancy/Members` Inertia page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "MembersPageProps.ts")]
pub struct MembersPageProps {
    /// The account whose members are listed.
    pub account: AccountSummaryDto,
    /// Accepted members of the account.
    pub members: Vec<MemberDto>,
    /// Pending invitations for the account.
    pub pending_invitations: Vec<InvitationDto>,
    /// Roles that may be assigned to members.
    pub available_roles: Vec<AccountRole>,
    /// Whether the actor may invite new members.
    pub can_invite: bool,
    /// Whether the actor may change member roles.
    pub can_update_role: bool,
    /// Whether the actor may remove members.
    pub can_remove_member: bool,
    /// Whether the actor may revoke pending invitations.
    pub can_revoke_invitation: bool,
}

impl InertiaPage for MembersPageProps {
    const COMPONENT: &'static str = "Tenancy/Members";
}

/// The five tenancy DTO `.ts` files, in alphabetical order.
pub const TENANCY_TYPE_FILES: [&str; 5] = [
    "AccountSettingsPageProps.ts",
    "AccountSummaryDto.ts",
    "InvitationDto.ts",
    "MemberDto.ts",
    "MembersPageProps.ts",
];

/// Shared `kit-core` enum files also exported by [`export_tenancy_types`] so
/// the output directory is self-contained.
const SHARED_CORE_TYPE_FILES: [&str; 3] = ["AccountKind.ts", "AccountMode.ts", "AccountRole.ts"];

/// Export all tenancy DTOs to `out_dir` and write a `tenancy.ts` barrel.
///
/// Also re-exports the shared `AccountKind`, `AccountMode`, and `AccountRole`
/// enums from `kit-core` with the same bytes [`kit_core::exports::export_core_types`]
/// writes, so the directory works standalone and coexists with the core barrel.
///
/// Returns the sorted list of filenames written, including `tenancy.ts`.
///
/// # Errors
///
/// Returns [`ExportError::Io`] when the output directory or barrel cannot be
/// written, or [`ExportError::Ts`] when `ts-rs` fails to render a type.
pub fn export_tenancy_types(out_dir: &Path) -> Result<Vec<String>, ExportError> {
    fs::create_dir_all(out_dir)?;

    let config = Config::new().with_out_dir(out_dir);
    AccountKind::export(&config)?;
    AccountMode::export(&config)?;
    AccountRole::export(&config)?;
    AccountSettingsPageProps::export(&config)?;
    AccountSummaryDto::export(&config)?;
    InvitationDto::export(&config)?;
    MemberDto::export(&config)?;
    MembersPageProps::export(&config)?;

    // Bare specifiers, no `.ts` extension: `tsc`/`vue-tsc` reject a `.ts` extension in an
    // import specifier unless `allowImportingTsExtensions` is on, and `ts-rs`'s own
    // inter-file imports are extensionless too.
    let mut barrel = String::from("// @generated by kit-tenancy — DO NOT EDIT MANUALLY.\n\n");
    for file in TENANCY_TYPE_FILES {
        let type_name = file.strip_suffix(".ts").unwrap_or(file);
        barrel.push_str(&format!("export type {{ {type_name} }} from './{type_name}';\n"));
    }
    fs::write(out_dir.join("tenancy.ts"), barrel)?;

    let mut written: Vec<String> = SHARED_CORE_TYPE_FILES
        .iter()
        .chain(TENANCY_TYPE_FILES.iter())
        .map(|file| (*file).to_owned())
        .collect();
    written.push("tenancy.ts".to_owned());
    written.sort();
    Ok(written)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use kit_core::exports::export_core_types;
    use tempfile::TempDir;

    use super::*;

    fn snapshot(dir: &Path) -> BTreeMap<String, String> {
        let mut files = BTreeMap::new();
        for entry in fs::read_dir(dir).expect("read temp dir") {
            let entry = entry.expect("dir entry");
            let name = entry.file_name().to_string_lossy().into_owned();
            let content = fs::read_to_string(entry.path()).expect("read ts file");
            files.insert(name, content);
        }
        files
    }

    fn assert_imports_resolve(files: &BTreeMap<String, String>) {
        for (name, content) in files {
            for line in content.lines().filter(|line| line.starts_with("import type {")) {
                let target = line
                    .split("from \"./")
                    .nth(1)
                    .and_then(|rest| rest.split('"').next())
                    .expect("import target");
                let target_file = format!("{target}.ts");
                assert!(
                    files.contains_key(&target_file),
                    "{name} imports unexported {target}"
                );
            }
        }
    }

    #[test]
    fn export_is_byte_for_byte_deterministic_and_sorted() {
        let first_dir = TempDir::new().expect("temp dir");
        let second_dir = TempDir::new().expect("temp dir");

        let first_written = export_tenancy_types(first_dir.path()).expect("first export");
        let second_written = export_tenancy_types(second_dir.path()).expect("second export");

        assert_eq!(first_written, second_written);
        assert_eq!(first_written.len(), 9);
        let expected = vec![
            "AccountKind.ts",
            "AccountMode.ts",
            "AccountRole.ts",
            "AccountSettingsPageProps.ts",
            "AccountSummaryDto.ts",
            "InvitationDto.ts",
            "MemberDto.ts",
            "MembersPageProps.ts",
            "tenancy.ts",
        ];
        assert_eq!(first_written, expected);
        let mut sorted = first_written.clone();
        sorted.sort();
        assert_eq!(first_written, sorted);

        let first = snapshot(first_dir.path());
        let second = snapshot(second_dir.path());
        assert_eq!(first.len(), 9);
        assert_eq!(first, second);
        assert_eq!(
            first.keys().map(String::as_str).collect::<Vec<_>>(),
            first_written.iter().map(String::as_str).collect::<Vec<_>>()
        );
    }

    #[test]
    fn barrel_is_extensionless_and_alphabetical() {
        let dir = TempDir::new().expect("temp dir");
        export_tenancy_types(dir.path()).expect("export");
        let barrel = fs::read_to_string(dir.path().join("tenancy.ts")).expect("read barrel");
        assert_eq!(
            barrel,
            "// @generated by kit-tenancy — DO NOT EDIT MANUALLY.\n\n\
             export type { AccountSettingsPageProps } from './AccountSettingsPageProps';\n\
             export type { AccountSummaryDto } from './AccountSummaryDto';\n\
             export type { InvitationDto } from './InvitationDto';\n\
             export type { MemberDto } from './MemberDto';\n\
             export type { MembersPageProps } from './MembersPageProps';\n"
        );
        assert!(!barrel.contains(".ts'"));
        assert!(!barrel.contains(".ts\""));
        assert_eq!(barrel.matches("export type {").count(), TENANCY_TYPE_FILES.len());
        let lines: Vec<&str> = barrel.lines().skip(2).collect();
        let mut sorted = lines.clone();
        sorted.sort_unstable();
        assert_eq!(lines, sorted);
    }

    #[test]
    fn generated_files_are_self_contained_and_leak_nothing() {
        let dir = TempDir::new().expect("temp dir");
        export_tenancy_types(dir.path()).expect("export");
        let files = snapshot(dir.path());
        assert_imports_resolve(&files);

        for (name, content) in &files {
            assert!(!content.contains("tokenHash"), "{name}: {content}");
            assert!(!content.contains("token_hash"), "{name}: {content}");
            assert!(!content.contains("bigint"), "{name}: {content}");
            for unexpanded in [
                "AccountId",
                "UserId",
                "MembershipId",
                "InvitationId",
                "IsoDateTime",
            ] {
                assert!(
                    !content.contains(&format!("import type {{ {unexpanded} }}")),
                    "{name} imports unexpanded {unexpanded}"
                );
                assert!(
                    !content.contains(&format!(": {unexpanded}")),
                    "{name} references unexpanded {unexpanded}"
                );
            }
        }

        let invitation = &files["InvitationDto.ts"];
        assert!(invitation.contains("id: string,"), "{invitation}");
        assert!(invitation.contains("accountId: string,"), "{invitation}");
        assert!(invitation.contains("expiresAt: string,"), "{invitation}");
        assert!(invitation.contains("acceptedAt: string | null,"), "{invitation}");
        assert!(invitation.contains("revokedAt: string | null,"), "{invitation}");
        assert!(invitation.contains("createdAt: string,"), "{invitation}");
        assert!(
            invitation.contains("import type { AccountRole } from \"./AccountRole\";"),
            "{invitation}"
        );

        let account = &files["AccountSummaryDto.ts"];
        assert!(account.contains("ownerUserId: string,"), "{account}");
        assert!(account.contains("memberCount: number,"), "{account}");
        assert!(account.contains("createdAt: string,"), "{account}");
        assert!(
            account.contains("import type { AccountKind } from \"./AccountKind\";"),
            "{account}"
        );
        assert!(
            account.contains("import type { AccountRole } from \"./AccountRole\";"),
            "{account}"
        );

        let member = &files["MemberDto.ts"];
        assert!(member.contains("userId: string,"), "{member}");
        assert!(member.contains("joinedAt: string,"), "{member}");

        let settings = &files["AccountSettingsPageProps.ts"];
        assert!(
            settings.contains("import type { AccountMode } from \"./AccountMode\";"),
            "{settings}"
        );
        assert!(
            settings.contains("import type { AccountSummaryDto } from \"./AccountSummaryDto\";"),
            "{settings}"
        );
        assert!(settings.contains("accountMode: AccountMode,"), "{settings}");
        assert!(settings.contains("canUpdate: boolean,"), "{settings}");
        assert!(settings.contains("canDelete: boolean,"), "{settings}");

        let members = &files["MembersPageProps.ts"];
        assert!(members.contains("pendingInvitations: Array<InvitationDto>,"), "{members}");
        assert!(members.contains("availableRoles: Array<AccountRole>,"), "{members}");
        assert!(members.contains("canInvite: boolean,"), "{members}");
        assert!(members.contains("canUpdateRole: boolean,"), "{members}");
        assert!(members.contains("canRemoveMember: boolean,"), "{members}");
        assert!(members.contains("canRevokeInvitation: boolean,"), "{members}");
    }

    #[test]
    fn exports_coexist_with_core_types_in_a_shared_directory() {
        let shared = TempDir::new().expect("temp dir");
        let core_only = TempDir::new().expect("temp dir");

        let core_written = export_core_types(core_only.path()).expect("core export");
        let core_snapshot = snapshot(core_only.path());
        assert_eq!(core_written.len(), 16);

        let tenancy_written = export_tenancy_types(shared.path()).expect("tenancy export");
        assert_eq!(tenancy_written.len(), 9);
        let tenancy_barrel =
            fs::read_to_string(shared.path().join("tenancy.ts")).expect("read tenancy barrel");
        let tenancy_snapshot = snapshot(shared.path());

        let overwritten = export_core_types(shared.path()).expect("core export into shared dir");
        assert_eq!(overwritten, core_written);
        let combined = snapshot(shared.path());
        assert_eq!(combined.len(), 22);

        // Core output is identical to a core-only export and its barrel is untouched.
        assert_eq!(
            fs::read_to_string(shared.path().join("index.ts")).expect("read index.ts"),
            core_snapshot["index.ts"]
        );
        for (name, content) in &core_snapshot {
            assert_eq!(combined.get(name), Some(content), "core file changed: {name}");
        }

        // Tenancy files and its barrel were not clobbered by the core export.
        assert_eq!(
            fs::read_to_string(shared.path().join("tenancy.ts")).expect("read tenancy barrel"),
            tenancy_barrel
        );
        for (name, content) in &tenancy_snapshot {
            assert_eq!(combined.get(name), Some(content), "tenancy file changed: {name}");
        }

        // Re-exporting tenancy is idempotent in the shared directory.
        let again = export_tenancy_types(shared.path()).expect("second tenancy export");
        assert_eq!(again, tenancy_written);
        let combined_again = snapshot(shared.path());
        assert_eq!(combined_again, combined);

        // Both barrels survive with their own contents.
        let index = fs::read_to_string(shared.path().join("index.ts")).expect("read index.ts");
        assert!(index.starts_with("// @generated by kit-core"));
        assert!(combined_again.contains_key("tenancy.ts"));
        assert_imports_resolve(&combined_again);
    }

    #[test]
    fn ids_round_trip_and_dtos_serialize_camel_case() {
        let membership = MembershipId::new();
        assert_eq!(membership.as_uuid().get_version_num(), 7);
        assert_eq!(
            MembershipId::parse(&membership.to_string()).expect("parse"),
            membership
        );
        assert_eq!(
            membership.to_string().parse::<MembershipId>().expect("from_str"),
            membership
        );
        assert_eq!(MembershipId::from(membership.as_uuid()), membership);
        let uuid: Uuid = membership.into();
        assert_eq!(uuid, membership.as_uuid());
        let json = serde_json::to_string(&membership).expect("serialize");
        assert_eq!(json, format!("\"{membership}\""));
        let back: MembershipId = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back, membership);
        assert!(MembershipId::parse("not-a-uuid").is_err());
        assert_ne!(MembershipId::default(), MembershipId::default());

        let invitation = InvitationId::new();
        assert_eq!(invitation.as_uuid().get_version_num(), 7);
        assert_eq!(
            InvitationId::parse(&invitation.to_string()).expect("parse"),
            invitation
        );
        assert_eq!(InvitationId::from_uuid(invitation.as_uuid()), invitation);
        let uuid: Uuid = invitation.into();
        assert_eq!(uuid, invitation.as_uuid());
        let json = serde_json::to_string(&invitation).expect("serialize");
        assert_eq!(json, format!("\"{invitation}\""));
        let back: InvitationId = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back, invitation);
        assert!(InvitationId::parse("nope").is_err());

        let account = AccountSummaryDto {
            id: AccountId::default(),
            kind: AccountKind::Organization,
            name: "Acme".to_owned(),
            slug: "acme".to_owned(),
            owner_user_id: UserId::default(),
            role: AccountRole::Owner,
            member_count: 2,
            created_at: IsoDateTime::now(),
        };
        let props = AccountSettingsPageProps {
            account: account.clone(),
            account_mode: AccountMode::Both,
            can_update: true,
            can_delete: false,
        };
        assert_eq!(
            AccountSettingsPageProps::COMPONENT,
            "Tenancy/AccountSettings"
        );
        let value = serde_json::to_value(&props).expect("serialize settings");
        assert_eq!(value["accountMode"], "both");
        assert_eq!(value["canUpdate"], true);
        assert_eq!(value["canDelete"], false);
        assert_eq!(value["account"]["ownerUserId"], account.owner_user_id.to_string());
        assert_eq!(value["account"]["memberCount"], 2);
        assert!(value["account"]["createdAt"].is_string());

        let member = MemberDto {
            id: MembershipId::default(),
            user_id: UserId::default(),
            name: "Ada".to_owned(),
            email: "ada@example.test".to_owned(),
            role: AccountRole::Member,
            joined_at: IsoDateTime::now(),
        };
        let invitation = InvitationDto {
            id: InvitationId::default(),
            account_id: account.id,
            email: "grace@example.test".to_owned(),
            role: AccountRole::Admin,
            expires_at: IsoDateTime::now(),
            accepted_at: None,
            revoked_at: None,
            created_at: IsoDateTime::now(),
        };
        let members = MembersPageProps {
            account,
            members: vec![member],
            pending_invitations: vec![invitation],
            available_roles: vec![
                AccountRole::Owner,
                AccountRole::Admin,
                AccountRole::Member,
            ],
            can_invite: true,
            can_update_role: true,
            can_remove_member: false,
            can_revoke_invitation: true,
        };
        assert_eq!(MembersPageProps::COMPONENT, "Tenancy/Members");
        let value = serde_json::to_value(&members).expect("serialize members");
        assert_eq!(value["canInvite"], true);
        assert_eq!(value["canUpdateRole"], true);
        assert_eq!(value["canRemoveMember"], false);
        assert_eq!(value["canRevokeInvitation"], true);
        assert_eq!(value["pendingInvitations"][0]["accountId"], members.account.id.to_string());
        assert_eq!(value["pendingInvitations"][0]["acceptedAt"], serde_json::Value::Null);
        assert_eq!(value["pendingInvitations"][0]["revokedAt"], serde_json::Value::Null);
        assert!(value["pendingInvitations"][0].get("tokenHash").is_none());
        assert!(value["pendingInvitations"][0].get("token_hash").is_none());
        assert!(value["members"][0]["joinedAt"].is_string());
        assert_eq!(value["availableRoles"][0], "owner");
    }
}
