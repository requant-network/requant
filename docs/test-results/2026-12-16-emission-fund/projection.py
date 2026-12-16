"""Independent CHAIN.md section 8 vectors; Python standard library only."""
import json

ceiling = 2**24 * 10**8
issued = fund = 0
checkpoints = {1, 2, 2_097_151, 2_097_152, 2_097_153}
rows = []
for height in range(1, 2_097_154):
    subsidy = max(25_000_000, max(0, ceiling - issued) // 2**22)
    required = subsidy * 6 // 100 if height <= 2_097_152 else 0
    issued += subsidy
    fund += required
    if height in checkpoints:
        rows.append(dict(height=height, subsidy_atoms=subsidy,
                         required_fund_atoms=required, issued_atoms=issued,
                         cumulative_required_fund_atoms=fund))
print(json.dumps(rows, indent=2))
