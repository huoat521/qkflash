# AT32F405 USB throughput

This note records where the bulk-transfer time on the AT32F405 programmer
currently goes, what is left to gain, and exactly how to pursue each remaining
item. It is scoped to raw USB throughput only. Real flash operations are
limited by QSPI and the NAND page cycle (about 13.5 MiB/s on a W25N01GV), so
none of the work below changes how fast a chip is actually read or programmed.

## Current state

Measured on firmware 6.4.1-at32 with dual bulk OUT endpoints, host Windows 11 /
Intel USB 3.20 xHCI. A bare `usb-benchmark` measures the USB transport ceiling;
pass `--verify` to also run the pattern check, which holds OUT about 4 MiB/s
below the pipe rate.

| Condition | IN | OUT |
|---|---:|---:|
| default (USB ceiling) | 41.6 MiB/s | 39.8 MiB/s |
| `--verify` | 41.3 MiB/s | 35.6 MiB/s |

High-speed bulk allows 13 transactions of 512 bytes per 125 us microframe,
which is 53.25 MB/s or **50.78 MiB/s**. That figure assumes the host schedules
every available slot and no other device competes, so it is a ceiling rather
than a target.

Against the original single-OUT firmware on matched default (no verify) terms, IN
went from 33.34 to ~41.6 MiB/s and OUT from 37.08 to ~39.8 MiB/s.

The changes already applied were:

- Firmware pre-fills both benchmark frames once per stream instead of
  regenerating an identical 32 KiB pattern before every batch.
- Firmware keeps a transfer queued behind the active IN one, so the
  IN-complete interrupt always has work to start.
- Dual bulk OUT endpoints (`0x01` / `0x02`) with ordered delivery, so one OUT
  endpoint stays armed while the other completes. Verify mode arms only one at
  a time so the pattern check can overlap the next receive.
- Host alternates stream writes across both OUT pipes and enables WinUSB
  `RAW_IO` per transfer when lengths are packet-aligned.
- Host drains stale IN data when opening the interface, so a stream interrupted
  mid-flight no longer wedges the device until it is physically replugged.

## Run-to-run stability

On an idle machine the benchmark is repeatable to well under 1 MiB/s:

| | min | max | mean | spread |
|---|---:|---:|---:|---:|
| IN | 41.39 | 41.75 | 41.51 | 0.35 |
| OUT | 36.85 | 37.68 | 37.35 | 0.84 |

Much wider swings (IN varying by 2 MiB/s, OUT dropping to 30 MiB/s) are
reproducible, but they come from the host, not from the device. The signature is
distinctive: the progress line prints a *cumulative* average, so a single stall
shows up as one sharp drop followed by a slow monotonic climb as the average
recovers. A genuinely slower link would instead read low and flat from the
first line.

Worked example from a 30.26 MiB/s OUT run: between the 20% and 25% marks,
3,276,800 bytes took 370 ms where the surrounding rate needs only 85 ms. That is
a single **285 ms stall**, after which the transfer resumed at full speed and
spent the rest of the run dragging the average back up.

Causes worth eliminating before trusting a number:

- Other traffic on the shared hub. Both neighbours are composite HID devices
  (one is a Keil CMSIS-DAP probe that also exposes a virtual COM port), and
  interrupt transfers are scheduled ahead of bulk.
- Host CPU contention. A WebView2 or browser workload, or a running
  `tauri dev`, is enough to delay URB completion handling.
- The QKFlash UI holding the device. WinUSB access is exclusive, so the UI and
  the CLI cannot both stream, and a recently closed UI may still be releasing
  the handle.

Discard the first run in any case; the first stream after enumeration is
slower, which is why every run opens at 34-35 MiB/s before settling.

## Where the remaining time goes

**IN direction.** At 41.51 MiB/s each 512-byte packet occupies 11.73 us against
an ideal 9.62 us. That is a per-packet overhead, not a per-transfer one, so it
cannot be amortised by sending larger buffers. It corresponds to the host
scheduling roughly **10.7 of the 13 possible transactions per microframe**. The
device-side pipeline is already gap-free by construction: one transfer is
active while the next is queued in the class, and the interrupt starts the
queued one directly. What is left is host scheduling, which no device-side
change can reach.

**OUT direction.** OUT runs 4.2 MiB/s behind IN. Halving the armed transfer
size on the device (32 KiB to 16 KiB, which doubles the number of transfer
boundaries) dropped OUT from 37.33 to 36.04 MiB/s, and that single data point
separates the deficit into two independent terms:

| Term | Cost | Effect on OUT |
|---|---:|---:|
| Per-chunk re-arm gap | 30 us per 32 KiB | 1.4 MiB/s |
| Per-packet overhead above IN | 0.88 us per packet | 2.8 MiB/s |

Solving the two chunk sizes gives a gap of **30 us per armed transfer** and a
gap-free wire time of 807 us per 32 KiB, i.e. 38.72 MiB/s if the gap vanished.

The gap itself is structural: a DWC2 endpoint can hold only one armed OUT
transfer, so between the last packet of one transfer and `usbd_ept_recv` for
the next, the device NAKs. **It is not firmware latency.** Re-arming from
`class_out_handler`, ahead of the rest of the BSP interrupt dispatch, was
implemented and measured at 37.30 MiB/s against a 37.33 baseline: no change.
The 30 us is the host controller's retry interval after it is NAKed, so
reordering device code cannot recover it. Only never letting the endpoint go
un-armed can.

The second term is the more interesting one, because the same 512-byte packet
costs 11.73 us inbound and 12.61 us outbound on the same bus. The most likely
explanation is USB 2.0 PING flow control: once the device NYETs or NAKs at a
chunk boundary, the host enters ping state for that endpoint and prefixes
subsequent data packets with a PING transaction until it gets an ACK, which
costs roughly the 0.9 us observed. That would make both terms symptoms of the
same root cause, and would mean closing the un-armed window recovers both.
This is inferred from timing, not proven; confirming it needs a hardware bus
analyser, and the cheaper alternative is simply to implement the fix and
measure.

Device-side FIFO pressure has been ruled out as a cause: see the FIFO sweep in
"Measured and rejected" below.

## How to measure

Comparing two firmware builds needs several runs each, not one. A single run
carries enough host-side jitter to invent or hide a 1 MiB/s difference:

```powershell
cd host\crates\qkflash-cli
$in = @(); $out = @()
1..6 | ForEach-Object {
  $v = (.\target\release\qkflash.exe usb-benchmark --json 2>$null |
        Select-String 'mib_per_second' |
        ForEach-Object { [double](($_ -split ':')[1].Trim(' ,')) })
  $in += $v[0]; $out += $v[1]
}
"IN  {0:N2}   OUT {1:N2}" -f ($in | Measure-Object -Average).Average,
                              ($out | Measure-Object -Average).Average
```

- Redirect stderr. The progress lines go there, and they otherwise interleave
  with the JSON on stdout.
- Leave `--verify` off to isolate the transport. Verification costs almost
  nothing on IN (host-side compare of a reusable pattern) but about 4 MiB/s on
  OUT because the device checks every word inline. The USB ceiling numbers in
  this document use the default (no `--verify`).
- Discard the first run; the first stream after enumeration is slower.
- Use a total of at least 32 MiB. The per-stream `USB_STREAM_BEGIN` and
  `USB_STREAM_STATUS` round trips are amortised over 1 MiB each, and were
  measured to be insignificant (4 MiB and 32 MiB totals give the same rate).
- Totals that are not a multiple of 512 exercise the non-packet-aligned path
  and are correspondingly slower. They are a correctness test, not a throughput
  test.

## Remaining optimisations, in priority order

### 1. Take the programmer off the shared hub

**No code. Likely the largest single gain available, and untested so far.**

The device is currently two hops from the controller and shares a USB 2.0 hub
with other active devices:

```
AT32 WinUSB (VID_2E3C PID_5780)
  -> generic USB 2.0 hub (VID_214B PID_7250)
       also hosting: USB Composite Device (VID_C251), USB Composite Device
       (VID_320F), and a second cascaded hub
  -> USB 3.0 root hub
  -> Intel USB 3.20 xHCI controller
```

Both neighbours enumerate a HID interface, and `VID_C251` is a Keil CMSIS-DAP
debug probe that also exposes a virtual COM port. Every device behind that hub
shares one high-speed bus, a HID endpoint polling at 1 kHz consumes an
interrupt transaction in every microframe, and interrupt transfers are
scheduled ahead of bulk. That is a direct, plausible explanation for only ~10.7
of 13 slots reaching the programmer.

How to test:

1. Plug the programmer straight into a motherboard rear port, ideally one that
   does not share a root hub with the keyboard and mouse.
2. Re-run the benchmark and compare.
3. To confirm the topology afterwards:

```powershell
$id = (Get-PnpDevice -PresentOnly | Where-Object FriendlyName -eq 'AT32 WinUSB').InstanceId
for ($i = 0; $i -lt 4 -and $id; $i++) {
  $dev = Get-PnpDevice -InstanceId $id
  "[$i] {0}  |  {1}" -f $dev.FriendlyName, $dev.InstanceId
  $id = (Get-PnpDeviceProperty -InstanceId $id -KeyName 'DEVPKEY_Device_Parent').Data
}
```

A direct root-port connection should show the root hub as the immediate parent.
Also worth trying: a different controller entirely (an AMD or ASMedia port, or
a PCIe USB card), since microframe packing is a host-controller behaviour and
varies noticeably between vendors.

Expected: unknown, but this is the only lever that acts on the term limiting
*both* directions, and it is the only one that costs nothing to try. It is also
the only way to improve IN, which has no device-side headroom left.

### 2. Second bulk OUT endpoint — done

Implemented. Descriptors, class driver, `usb_device.c` receive path, and the
host WinUSB writer all alternate across `0x01` / `0x02`. Completions are
delivered to the protocol engine in schedule order even if endpoint 2 finishes
first.

Measured effect without `--verify`: OUT rose from ~37 to ~39.8 MiB/s. The
remaining IN/OUT gap (~1.8 MiB/s) is host scheduling, not an un-armed endpoint.

With verify on, the firmware sets `max_armed = 1` so the pattern check can
overlap the next receive; flooding both pipes in that mode made both buffers
complete before either was checked and *lowered* OUT to ~34 MiB/s. The host
matches that with a single in-flight chunk when verify is enabled.

Host and firmware must be updated together: a new host writing `0x02` against
old single-OUT firmware times out, and new firmware that arms both endpoints
against an old host that only writes `0x01` desynchronises the stream.

### 3. Descriptor (scatter/gather) DMA

**Large change, and only worth starting after confirming the silicon supports
it.** Dual OUT already closed the un-armed OUT window. Descriptor DMA would
still help if you want the same continuous-arm behaviour with a single
endpoint and no wire-format change, or for IN. Check the `GHWCFG4` bits below
first.

**Verify support first.** The AT32 BSP does not expose `GHWCFG` at all, and
`dcfg_bit` in `at32f402_405_usb.h` marks bits [31:13] reserved, so the
`DescDMA` enable bit (DCFG bit 23) is not reachable through the BSP structs.
Whether the hardware has the option is a synthesis parameter reported by
`GHWCFG4` at global offset 0x50:

- bit 30 `DescDMAEnabled`: 1 means the core was built with scatter/gather DMA.
- bit 31 `DescDMA`: 1 means software can enable it dynamically after reset.

Add this temporarily to `usb_device_init()` in `usb_device.c`, after
`usbd_init()`, and read it on the debug UART (USART1, 115200 8-N-1, J3 pin 3 is
TX on PA9):

```c
{
    volatile uint32_t *global = (volatile uint32_t *)OTGHS_BASE;
    char line[96];
    snprintf(line, sizeof(line),
             "GHWCFG2=%08lX GHWCFG3=%08lX GHWCFG4=%08lX\r\n",
             (unsigned long)global[0x48 / 4], (unsigned long)global[0x4c / 4],
             (unsigned long)global[0x50 / 4]);
    debug_uart_write(line);
}
```

`GHWCFG3[31:16]` also reports the total DFIFO depth in 32-bit words, which is
the authoritative check on the 1024-word budget assumed in `usb_conf.h`.

If `GHWCFG4` bit 30 is clear, stop: the option is not present and item 2 is the
only way to attack the re-arm gap. If it is set, enabling it means
setting `GAHBCFG.DMAEn = 1` (already done) together with `DCFG` bit 23, then
replacing every `usbd_ept_send`/`usbd_ept_recv` call with descriptor-list
setup. That is effectively a rewrite of the endpoint layer of the BSP, so treat
it as a multi-day change, and expect to maintain it as a permanent override
under `bsp-overrides/`.

## Measured and rejected

Recorded so these are not re-litigated. All measured on the hardware described
above.

| Idea | Result |
|---|---|
| Host request queue depth 2 -> 4 | No change (IN 33.33 vs 33.34). The host request pipeline was never starved; the device sets the pace. Depth 4 was kept only as margin for a loaded machine. |
| WinUSB `RAW_IO` | Worth about +3% on IN, but only once the firmware stopped being the bottleneck. Kept, gated per transfer on 512-byte alignment. Enabling it unconditionally makes any non-aligned transfer fail outright, which `--total 100000` reproduces. |
| Larger host URBs (64/128/256 KiB spanning several device chunks) | IN 39.24 -> 39.53 -> 39.75 -> 39.93, OUT 37.77 -> 37.67 -> 37.67 -> 37.42. Real but marginal on IN and negative on OUT, confirming per-URB overhead is not the limit. Not kept: the added chunking complexity is not worth ~1%. |
| Re-arming the OUT endpoint from `class_out_handler` | Implemented and measured: OUT 37.30 against a 37.33 baseline, i.e. no change. A hook was added to the winusb class override so the next buffer was armed at the head of the OUT completion interrupt instead of after `usbd_irq_handler` returned. The 30 us boundary gap is the host controller's post-NAK retry interval, not device dispatch latency, so no amount of reordering firmware reaches it. Reverted. |
| Enlarging the RX FIFO | Actively harmful. RX 512 -> 728 words (funded by dropping EP1 TX to 128) took OUT from 37.33 to 36.30. A deeper RX FIFO leaves more data in flight when a transfer ends, which delays the transfer-complete interrupt and *lengthens* the re-arm gap. This also rules out RX FIFO pressure, and therefore FIFO-driven NYET, as the cause of OUT's per-packet penalty. |
| Shrinking the RX FIFO | RX 512 -> 320 words gave OUT 37.16, within noise of the 37.33 baseline. The curve is flat below 512 and falls above it, so 512 is the optimum and the knob is exhausted in both directions. |
| Enlarging the EP1 TX FIFO beyond 320 words | Cannot help, now confirmed by measurement rather than arithmetic. Cutting EP1 TX from 320 to 128 words, one single packet, left IN unchanged at 41.55 against 41.64. The endpoint is over-provisioned by 2.5x and the AHB refill path was never the constraint: at 216 MHz by 32 bits with INCR16 bursts it delivers about 86 MB/s against a 41 MB/s drain. 192 words could be reclaimed, but nothing needs them. |
| Raising `NP_AT32_MAX_PAYLOAD` above 32 KiB | Blocked by SRAM. Bigger chunks do amortise the OUT re-arm gap, and the 16 KiB experiment puts a number on it: each doubling of the chunk halves a 30 us per-chunk cost, so 48 KiB would be worth about +0.45 MiB/s and 64 KiB about +0.7 MiB/s. Two 64 KiB frames need 128 KiB against 102 KiB of SRAM, and two 48 KiB frames would consume nearly all remaining headroom. `NP_AT32_MAX_PAYLOAD` is also reported to the host as `max_payload` and used by `flash_engine.c`, so changing it is not local. |
| Lowering the armed OUT transfer to 16 KiB | Kept only as an experiment. OUT fell from 37.33 to 36.04 because the number of re-arm gaps doubled. This is the measurement the whole OUT analysis above is derived from; the 30 us gap and the 0.88 us per-packet term come from solving the two chunk sizes together. Reverted. |
| Increasing `CANCELLABLE_STREAM_CHUNK` above 1 MiB | No measurable benefit; 4 MiB and 32 MiB totals give identical rates, so the per-stream round trips are already insignificant. Raising it would only make aborts less responsive. |

## Budgets and constraints

**SRAM.** Application A/B have 102 KiB (104,448 bytes) at 0x20000000.

| Item | Bytes |
|---|---:|
| `frames[2][33280]` (two stream buffers) | 66,560 |
| Other ZI-data, including stack and heap | 3,380 |
| RW-data | 572 |
| Free | 33,936 |

A third 32 KiB frame does not fit. Two 48 KiB frames (96 KiB) would fit only by
consuming nearly all the remaining headroom, which is not worth the stack risk.

**OTG FIFO RAM.** 4 KiB, expressed in 32-bit words in `usb_conf.h`. Confirm the
depth against `GHWCFG3[31:16]` before assuming 1024.

| Region | Words | Bytes | Swept? |
|---|---:|---:|---|
| `USBD2_RX_SIZE` | 512 | 2048 | Yes: 320, 512, 728. 512 is the optimum. |
| `USBD2_EP0_TX_SIZE` | 64 | 256 | No, control only. |
| `USBD2_EP1_TX_SIZE` (bulk IN) | 320 | 1280 | Yes: unchanged down to 128. |
| `USBD2_EP2..7_TX_SIZE` (unused, 20 each) | 120 | 480 | Reclaimable, but nothing needs the space. |
| Total | 1016 | 4064 | |

Both knobs have been swept against the benchmark and neither has anything left
to give, so this table is a record rather than a starting point.
