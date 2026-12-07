namespace Compuse.VerifyAfterAction;

/// <summary>
/// Refusal and failure code vocabulary for <c>verify_after_action</c>. Codes are
/// open strings on <c>RefusalInfo</c>/<c>FailureInfo</c>, matching the product
/// convention; callers may branch on this vocabulary without guessing.
/// </summary>
public static class VerifyAfterActionCode
{
    public const string BackgroundUnavailable = "background_unavailable";
    public const string StaleIdentity = "stale_identity";
    public const string AmbiguousTarget = "ambiguous_target";
    public const string TargetNotFound = "target_not_found";
    public const string TargetExited = "target_exited";
    public const string PostconditionTargetMissing = "postcondition_target_missing";
    public const string VerificationUnavailable = "verification_unavailable";
    public const string VerificationFailed = "verification_failed";
    public const string InvalidAction = "invalid_action";
    public const string DriverPermissionDenied = "driver_permission_denied";
    public const string DriverError = "driver_error";
    public const string DriverUnavailable = "driver_unavailable";
    public const string Cancelled = "cancelled";
    public const string SnapshotIncomplete = "snapshot_incomplete";
    public const string CoordinatesOutOfBounds = "coordinates_out_of_bounds";
    public const string CoordinatesUnavailable = "coordinates_unavailable";
    public const string TransitionBaselineViolated = "transition_baseline_violated";
    public const string IdentityUnavailable = "identity_unavailable";
}
