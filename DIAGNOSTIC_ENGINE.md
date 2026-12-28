# Diagnostic engine

The engine looks for an endpoint sample above the threshold in the last 60 seconds. Findings remain available briefly after latency recovers. It compares the spike with up to 30 earlier samples for the same target, including the gateway median and available Wi-Fi signal. It displays traffic rates and a nearby timeline event when available.

A signal drop or gateway increase can suggest local link instability. High upload or download activity can suggest queueing. Other cases may reflect upstream congestion or endpoint delay. The confidence label is a heuristic. A moderate label requires a gateway increase against at least three earlier samples.

A finding cannot establish a root cause or reveal game server latency. Compare another authorized target or connection type before acting.

Alerts require repeated measurements for high latency, probe failures, weak signal, route loss and configured traffic thresholds. Cooldowns suppress repeated alerts. Quiet mode suppresses Windows notifications during named sessions while events remain available locally.
