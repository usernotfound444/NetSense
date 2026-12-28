# Security

NetSense uses fixed Windows API calls and fixed PowerShell scripts for on-demand information and native file dialogs. User input is validated before diagnostic requests. The speed test restricts curl to HTTPS and disables curl configuration files. It does not follow redirects.

The app does not capture packets, inspect communications, modify network settings or inject into games. Windows startup is an explicit, reversible current-user option. The app does not require administrator access for ordinary monitoring.

Automated QA can use fixed filenames within an explicitly supplied data directory. The QA TLS certificate option applies only to loopback HTTPS with an explicit data directory. These options do not change Windows trust settings.

Report security issues privately to the repository owner.
