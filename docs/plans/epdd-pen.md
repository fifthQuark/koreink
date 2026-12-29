# epdd pen path for the mouse cursor (work in progress, branch `epdd-pen`)

Not merged or released. Kept apart until we know whether testing r16 already fixes the cursor's
jitter on the Go Color 7 Gen 2.

## What happens today

- Kore Ink commits to the `onyx-epd` KMS card. The kernel driver copies each commit into its shadow
  buffer and keeps **one** damage rectangle, the union of everything since epdd last read
  `/dev/onyx-epd` (`struct onyx_epd_damage {seq, x, y, w, h, width, height, stride}`).
- epdd reads that rectangle and picks the waveform itself (auto, motion, pen fast path). Under
  `policy = driver` Kore Ink only sends hints, and since D96 a moving cursor is classed like a pen
  stroke (`why = pen`, class `text`).
- The epdd adapter turns hints into FIFO lines on `/run/epd/app`: `profile app=… reset … sat=1.0`
  and, with `--clean`, `clean`. Nothing it sends can start epdd's pen fast path, so the cursor is
  drawn as epdd's own guess for a small changed area.

## What Kore Ink now offers (this branch)

`koreink-adapter-epdd --pen` adds one FIFO line for every hint whose reason is `pen`:

    pen X Y W H

in panel pixels, the smallest rectangle around the hint's areas. It is off by default because
epdd does not read this line yet; an unknown line must be ignored by epdd for it to be safe.

## What epdd would need

epdd's source is not in a repository this work can reach, so this is a guess to check against it:

1. Read `pen X Y W H` from the FIFO and treat the next damage read inside that area as a pen
   update, with the same waveform and partial-update path that its own pen input uses.
2. Do not wait for a pen device: the cursor comes from a mouse or touchpad.
3. Ignore the line after a short time with no new damage, so a stale line never changes a later
   page turn.
4. Because the kernel merges damage until it is read, the cursor's old and new spots arrive as one
   rectangle; reading at the pen path's rate keeps that rectangle small.

## Next

- Wait for Erez's word on r16.
- Read epdd's pen path to confirm or correct the list above, then change epdd and turn `--pen` on
  in the Boox's service file.
