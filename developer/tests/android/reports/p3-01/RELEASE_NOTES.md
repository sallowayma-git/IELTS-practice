# IELTS EVO Android 0.2.0-beta.3

Internal preview, version code 4. Package `org.ielts.evo.android.debug` and the authorized persistent preview signing certificate remain unchanged. This is not a store release.

Settings now offers **Export backup** for saved drafts, practice history, annotations and their frozen article versions. Choose a destination in the Android system file picker. The application prepares and validates a versioned ZIP before opening the picker, then verifies the saved file before reporting success.

The backup is unencrypted. Store it in a trusted location. It excludes appearance settings, unused bundled articles and signing credentials. This version exports backups; restore and preview are tracked separately in P3-02 and are not available here.

Cancellation, unavailable storage, incomplete writes and failed verification preserve learning data. Retry creates a new snapshot. An interrupted export is never automatically reported as successful; an incomplete destination document may need to be removed manually. Rotation retains the current operation.

Room remains at schema 2. Existing reading, history management and annotations remain available. The release kit must contain fresh successful device and original-APK upgrade results for its exact source and APK; historical evidence does not validate this changed application.
