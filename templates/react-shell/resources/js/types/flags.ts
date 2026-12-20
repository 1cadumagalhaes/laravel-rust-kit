/**
 * Inertia page prop contracts for `kit-flags`.
 *
 * All DTOs and input schemas are re-exported verbatim from `./generated/flags`.
 * This module is omitted from lean applications generated without the `flags`
 * module.
 */
export type {
  CreateExperimentInput,
  CreateFlagInput,
  ExperimentDto,
  ExperimentResultsDto,
  ExperimentStatus,
  ExperimentSubjectType,
  ExperimentVariant,
  FeatureFlagDto,
  FlagRuleDto,
  FlagScopeType,
  OutcomeMetricsDto,
  UpdateExperimentInput,
  UpdateFlagInput,
  UpsertFlagRuleInput,
  VariantResultsDto,
} from './generated/flags';
