# Architecture

One Rust package exposes a library and a short-lived CLI. The dispatcher validates arguments before invoking commands. doctor reads platform facts. trace streams bounded legacy CSV records and keeps selected intervals in capture order. metrics sorts a copy and computes nearest ranks and compensated totals. report validates metadata, stages a synced JSON record and publishes by creating a hard link without replacing the destination. A run stores the manifest and trace. Metrics are recalculated on comparison.

series loads pairs sequentially, checks the control across phases and reports run-level variation. Files are local checkpoints. The software has no resident service, network client, privileged helper or profile installer.
