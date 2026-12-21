# New boxes and GB300 trays (controller, on demand)

Read this before registering a box, running `utils/deploy.sh`, or reaching, probing,
initializing or tunnelling to a GB300 tray. The authorization rules stay in the
[controller skill](SKILL.md#new-boxes-and-gb300-trays--hostsmd) and bind here too: RAID setup
only on the user's request for that box; trays only those the user names in this session.

## Setup docker and model on new host with RAID

Only when the user requests it for that box, before registering its model directory.
`$AKAO_REPO_ROOT/utils/deploy.sh` (its header lists what it does and refuses) puts every
unused NVMe disk into RAID0 at `/mnt/raid` and moves Docker's and containerd's roots
there.

1. Record and run the dry run: `ssh <nick> 'sudo bash -s --' < "$AKAO_REPO_ROOT/utils/deploy.sh"`.
   Selected disks will be wiped: take unintended disks or existing containers to the
   user (`--hide-containers` only with the owners' agreement through the user).
2. In the next record, `ssh <nick> 'sudo bash -s -- --yes' < ...` with `tee` to a log.
3. `akao host add <nick> --home <dir> --model /mnt/raid/models`, then init normally.
   Store models in `/mnt/raid/models`; never download weights without asking the user.

## Greenhouse GB300 trays

Trays are named `<NN>-f3`: NVIDIA ARM64 boxes in an external cloud behind `gb300-proxy`,
loaned and reclaimed.
Their workers reach the gateway through the console: keep
`$AKAO_REPO_ROOT/utils/agent_greenhouse.sh tunnel <nick>...` running in your own window
(with `AKAO_CONFIG_ROOT`); check with `agent_greenhouse.sh check <nick> akao_<name>`.
