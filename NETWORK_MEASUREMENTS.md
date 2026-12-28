# Network measurements

## Rates and usage

GetIfTable2 supplies 64-bit interface octet counters. The selected interface rate is the counter difference multiplied by eight, divided by monotonic elapsed seconds and 1,000,000. Counter decreases, missing baselines and gaps of at least 60 seconds yield unavailable rates. Usage sums valid counter differences for the selected interface. It includes local traffic and may differ from ISP billing.

Automatic selection follows the Windows best IPv4 route to 1.1.1.1. This local route lookup sends no packets. Split VPN routes may differ for other destinations. Select a specific adapter in Settings when needed. Link speed is negotiated interface speed and does not measure internet throughput.

GetAdaptersAddresses supplies addresses, DNS servers and gateways. Configuration is cached for up to 15 seconds. An adapter change can therefore briefly leave details unavailable.

## Latency

IPv4 ICMP echo uses Windows IP Helper with a 1.2 second timeout. A failed DNS lookup or unavailable API is excluded from the attempted-probe denominator. A reply with a failure status or an ICMP timeout counts as an unsuccessful probe. Filtering and endpoint problems can produce failures even when other services work.

Percentiles use nearest rank. Jitter is the mean absolute difference between adjacent successful samples, excluding pairs separated by a missing reply. Statistics use up to 300 recent samples for the selected target. Gateway probes use the selected route gateway where an IPv4 address is available.

## Speed tests

A user supplies authorized HTTPS download and upload URLs. Downloads are limited to 10 MB and uploads send 1 MB. Upload responses are limited to 1 MB. Rates use payload bytes and elapsed wall time, including connection and server response time. Loaded ICMP samples are collected only while a transfer is active. Short transfers may yield no samples. A latency increase can indicate queueing and does not prove router bufferbloat.

## Wi-Fi

WLAN signal quality is the percentage reported by Windows. Surveys run on request and may require location permission. Channel proximity uses a 20 MHz estimate. Actual channel widths, interference and radio conditions may differ.
