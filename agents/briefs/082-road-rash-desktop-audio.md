<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# Road Rash desktop audio continuity

Keep the desktop SDL3 stream running once it has started. The count from
[`SDL_GetAudioStreamQueued`](https://wiki.libsdl.org/SDL3/SDL_GetAudioStreamQueued)
measures unprocessed stream input. Keep the 75 ms reserve when powering on
or explicitly clearing playback, and the 50 ms refill threshold while running.
Rebase a late host deadline without resetting the audio stream.

Exercise startup, consumption, late deadline rebasing and explicit clearing
on an SDL dummy device. Compare audio gaps on the same Original replay
through The City, retaining the FZ-1 BIOS and stock guest clock.
