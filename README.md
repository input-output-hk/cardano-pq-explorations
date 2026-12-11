# Cardano Post-Quantum Explorations

Research reports and experiments, focused on migrating Cardano to quantum-safe cryptography.

This repository brings together explorations and analyses of Cardano’s
post-quantum migration, with technical reports, prototypes, and benchmarks
examining possible approaches and their trade-offs. The work is ongoing
and will evolve as the research develops.

> **⚠️ Important Disclaimer & Acceptance of Risk**
>
> This is a proof-of-concept implementation that has not undergone security auditing. This code is provided "as is" for research and educational purposes only. It has not been subjected to a formal security review or audit and may contain vulnerabilities. **Do not use this code in production systems or any environment where security is critical without conducting your own thorough security assessment.** By using this code, you acknowledge and accept all associated risks, and our company disclaims any liability for damages or losses.

## Contents

- **[reports/pdf/](reports/pdf/)**: public PDF reports.
- **[reports/source/](reports/source/)**: report sources, figures, and build instructions.
- **[experiments/](experiments/)**: prototypes and benchmarks.
- **[tools/](tools/)**: interactive tools, including the [PQ chain growth calculator](https://input-output-hk.github.io/cardano-pq-explorations/).
- **[external/](external/)**: pinned dependency forks used by the experiments, included as Git submodules.

## Scope

The work examines post-quantum signature schemes and their integration into
Cardano, including consensus, transaction witnesses, and Plutus verification.
The experiments measure cryptographic costs, chain growth, and block
propagation to inform the migration roadmap.

## License

Copyright 2025 Input Output Global

Licensed under the Apache License, Version 2.0 (the "License"). You may not use this repository except in compliance
with the License. You may obtain a copy of the License at http://www.apache.org/licenses/LICENSE-2.0

Unless required by applicable law or agreed to in writing, software distributed under the License is distributed on an "
AS IS" BASIS, WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied. See the License for the specific
language governing permissions and limitations under the License
