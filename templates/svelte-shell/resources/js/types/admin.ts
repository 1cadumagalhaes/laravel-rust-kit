/**
 * Inertia page prop contracts for `kit-admin`.
 *
 * All DTOs and filters are re-exported verbatim from `./generated/admin`;
 * shared account primitives come from `./generated`. This module is omitted
 * from lean applications generated without the `admin` module.
 */
export type {
  AccountsFilter,
  AdminAccountDto,
  AdminAccountsPageProps,
  AdminAuditPageProps,
  AdminBillingPageProps,
  AdminDashboardPageProps,
  AdminFailedJobDto,
  AdminFlagsPageProps,
  AdminJobDto,
  AdminJobsPageProps,
  AdminPaymentDto,
  AdminSubscriptionDto,
  AdminUserDetailDto,
  AdminUserDetailPageProps,
  AdminUserDto,
  AdminUsersPageProps,
  AuditEventDto,
  AuditFilter,
  AuditFilterDto,
  BillingFilter,
  JobsFilter,
  PaginationMeta,
  PaginationParams,
  UsersFilter,
} from './generated/admin';

export type { AccountKind, BillingProviderId } from './generated';
