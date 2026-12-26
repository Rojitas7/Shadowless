# Media process lifecycle

Core owns user-requested trim, merge, export, and Replace jobs. The requester
gets a deferred reply while its connection is open. Control subscribers get
progress and the terminal event, even after the requester disconnects.

| Scenario | Export and publication | Temporary output |
| --- | --- | --- |
| Hide the overlay | The job continues and publishes on success. | The worker owns it until publication or cleanup. |
| Close or disconnect the UI | The job continues. Core drops the reply to the closed connection and still sends terminal events to subscribers. | The worker owns it until publication or cleanup. |
| Explicit `cancel-trim` | Core cancels the active export. If the requester sends the cancel, its replies stay in command order. | The worker kills and reaps the tool, then removes the stage. |
| Graceful Core shutdown | `quit`, Linux SIGTERM/SIGINT, and delivered Windows console control events use the same cancel-and-join path. | The worker kills and reaps the tool, then removes the stage before Core exits. |
| SIGKILL, crash, or forced Windows termination | The OS terminates the owned child. A completed publication stays published. | The next startup checks the abandoned lease and the existing Replace journal. |
| System crash or power loss | Any interrupted Replace is handled by the durable Recovery Store journal on restart. | Startup checks abandoned leases. Recovery depends on what the filesystem persisted. |

## Processes

- On Linux (including Arch Linux and CachyOS), Core sets
  `PR_SET_PDEATHSIG` to SIGKILL before exec and checks the parent PID again to
  cover the race between fork and installing the signal. The spawning worker
  lives until it has waited for the child. This covers the direct media tools.
  Linux may clear the signal on a credential-changing exec, and an environment
  that blocks the setup makes the tool fail to start. An orphan's reaping after
  abrupt Core death is the responsibility of the system's reaper.
- On Windows 10 and 11, Core assigns the media process to a
  `KILL_ON_JOB_CLOSE` Job Object at process creation. This covers descendants
  in the job and removes the gap between spawning and assigning the process.
  The child inherits only its three standard handles. A Windows job policy that
  prevents assignment makes the tool fail to start.
- Windows Core without an attached console can shut down gracefully through
  `quit`. Windows can cut console-close or system-shutdown cleanup short, and
  some processes receive no console notification at logoff. Forced termination
  still closes the job and leaves any remaining staging for startup recovery.
  [Windows console control handlers](https://learn.microsoft.com/en-us/windows/console/setconsolectrlhandler)
- Core signals only children it spawned. The Recovery Store lock stays
  close-on-exec on Linux and outside the inherited handle list on Windows.

## Staging and recovery

Trim and merge write into sibling files with a random
`.shadowless-trim-owned-<id>` stem. A locked `.lease` file owns that stem
before Core creates any output, chapter metadata, concat list, or origin
probe. The OS releases the lock when Core exits. Startup checks the configured
and default clips roots and their direct clip subdirectories. It removes only
regular files with a recognized stem and suffix whose matching lease it can
lock and verify. A live, missing, or inaccessible lease leaves artifacts
alone. An incomplete lease record can remain if Core dies before creating
any staging files. Files from older versions without ownership records are
kept. Directory links are skipped.

New clips publish only after FFmpeg succeeds, the output is flushed, and the
final cancellation check passes. Publication uses an atomic, no-clobber
operation. Replace uses the existing Recovery Store transaction. Before
commit, cancellation or restart discards the staged output and preserves or
restores the original. After commit, the complete replacement is visible and
the original remains recoverable under the configured retention policy.
