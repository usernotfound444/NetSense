# Diagnostic engine

The engine compares the latest endpoint latency with the configured threshold. Findings show the current gateway latency, traffic rates, recent endpoint median and any available Wi-Fi signal change. A gateway increase over the recent median or a signal drop can suggest local instability. High upload or download activity can suggest queueing. Other cases remain possible upstream or endpoint delays.

These are heuristic correlations. Thresholds cannot establish a root cause or identify a game server. Compare another authorized target or connection type before acting.

Alerts require repeated measurements for high latency, probe failures, weak signal and route loss. Cooldowns suppress repeated alerts. Quiet mode suppresses Windows notifications during named sessions while events remain available locally.
