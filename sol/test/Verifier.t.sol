// SPDX-License-Identifier: MIT OR Apache-2.0
pragma solidity ^0.8.25;

interface Vm {
    function readFile(string calldata) external view returns (string memory);
    function parseJsonString(string calldata, string calldata) external pure returns (string memory);
    function parseJsonStringArray(string calldata, string calldata) external pure returns (string[] memory);
    function parseBytes(string calldata) external pure returns (bytes memory);
    function parseBytes32(string calldata) external pure returns (bytes32);
    function etch(address, bytes calldata) external;
    function envOr(string calldata, string calldata) external view returns (string memory);
    function getCode(string calldata) external view returns (bytes memory);
}

interface IProofVerifier {
    function verify(bytes calldata proof, bytes32[] calldata publicInputs) external view returns (bool);
}

/// Runs against one generated verifier and its fixture, chosen by NBLS_CASE (default "smoke"):
/// contract src/<Contract>.sol from sol/fixtures/<case>/case.json and proof from sol/fixtures/<case>/proof.json.
contract VerifierTest {
    Vm internal constant VM = Vm(address(uint160(uint256(keccak256("hevm cheat code")))));
    uint256 internal constant R = 0x73eda753299d7d483339d80809a1d80553bda402fffe5bfeffffffff00000001;
    uint8 internal constant EMPTY = 0xff;
    uint8 internal constant ALWAYS_ONE = 0xfd;
    uint8 internal constant LONG_ONE = 0xfc;
    bytes internal constant RETURN_ONE = hex"600160005260206000f3";
    bytes internal constant RETURN_ONE_IN_64_BYTES = hex"600160005260406000f3";

    IProofVerifier internal verifier;
    bytes internal proof;
    bytes32[] internal inputs;

    function setUp() public {
        string memory c = VM.envOr("NBLS_CASE", string("smoke"));
        string memory dir = string.concat("fixtures/", c, "/");
        string memory contractName = VM.parseJsonString(VM.readFile(string.concat(dir, "case.json")), ".contract");
        bytes memory code = VM.getCode(string.concat(contractName, ".sol:", contractName));
        address deployed;
        assembly {
            deployed := create(0, add(code, 0x20), mload(code))
        }
        require(deployed != address(0), "deploy failed");
        verifier = IProofVerifier(deployed);
        string memory j = VM.readFile(string.concat(dir, "proof.json"));
        proof = VM.parseBytes(string.concat("0x", VM.parseJsonString(j, ".proof")));
        string[] memory pis = VM.parseJsonStringArray(j, ".public_inputs");
        for (uint256 i = 0; i < pis.length; ++i) {
            inputs.push(VM.parseBytes32(string.concat("0x", pis[i])));
        }
    }

    function test_honest_proof_verifies() public view {
        require(proof.length == 512, "proof length");
        require(verifier.verify(proof, inputs), "honest proof rejected");
    }

    function test_every_public_input_is_bound() public view {
        for (uint256 i = 0; i < inputs.length; ++i) {
            bytes32[] memory bad = inputs;
            bad[i] = bytes32(uint256(bad[i]) ^ 1);
            require(!verifier.verify(proof, bad), "tampered input accepted");
        }
    }

    function test_input_at_or_above_order_rejected() public view {
        if (inputs.length == 0) return;
        bytes32[] memory bad = inputs;
        bad[0] = bytes32(uint256(bad[0]) + R);
        require(uint256(bad[0]) >= R, "setup");
        require(!verifier.verify(proof, bad), "non-canonical input accepted");
    }

    function test_lengths_rejected() public view {
        require(!verifier.verify(bytes.concat(proof, hex"00"), inputs), "long proof accepted");
        bytes memory shortProof = new bytes(511);
        require(!verifier.verify(shortProof, inputs), "short proof accepted");
        bytes32[] memory more = new bytes32[](inputs.length + 1);
        require(!verifier.verify(proof, more), "long input accepted");
        if (inputs.length > 0) {
            bytes32[] memory fewer = new bytes32[](inputs.length - 1);
            require(!verifier.verify(proof, fewer), "short input accepted");
        }
    }

    function test_every_proof_word_is_bound() public view {
        for (uint256 w = 0; w < 16; ++w) {
            bytes memory bad = bytes.concat(proof);
            uint256 pos = w * 32 + 31;
            bad[pos] = bytes1(uint8(bad[pos]) ^ 1);
            require(!verifier.verify(bad, inputs), "tampered proof word accepted");
        }
    }

    function test_zero_proof_rejected() public view {
        require(!verifier.verify(new bytes(512), inputs), "all-zero proof accepted");
    }

    function test_swapped_points_rejected() public view {
        bytes memory bad = bytes.concat(proof);
        for (uint256 i = 0; i < 128; ++i) {
            (bad[i], bad[384 + i]) = (bad[384 + i], bad[i]);
        }
        require(!verifier.verify(bad, inputs), "A and C swapped accepted");
    }

    /// Copy of the verifier's runtime code with the one STATICCALL to `from` redirected to `to`.
    function _patched(uint8 from, uint8 to) internal view returns (bytes memory) {
        return _redirect(address(verifier).code, from, to);
    }

    /// `code` with its one STATICCALL to `from` redirected to `to`.
    function _redirect(bytes memory code, uint8 from, uint8 to) internal pure returns (bytes memory) {
        uint256 hits;
        for (uint256 i = 0; i + 3 < code.length; ++i) {
            if (code[i] == 0x60 && uint8(code[i + 1]) == from) {
                uint8 op = uint8(code[i + 2]);
                if (op >= 0x60 && op <= 0x7f) {
                    uint256 j = i + 3 + (op - 0x5f);
                    if (j < code.length && code[j] == 0xfa) {
                        code[i + 1] = bytes1(to);
                        ++hits;
                    }
                }
            }
        }
        require(hits == 1, "precompile call site not unique");
        return code;
    }

    function test_fails_closed_when_each_precompile_is_absent() public {
        uint8[3] memory pcs = [uint8(0x0b), uint8(0x0c), uint8(0x0f)];
        for (uint256 k = 0; k < 3; ++k) {
            if (inputs.length == 0 && k < 2) continue;
            address copy = address(uint160(0xC0DE00 + k));
            VM.etch(copy, _patched(pcs[k], EMPTY));
            require(!IProofVerifier(copy).verify(proof, inputs), "verified with a precompile absent");
        }
    }

    function test_pairing_result_alone_rejects_forgeries() public {
        if (inputs.length == 0) return;
        address copy = address(0xC0DE10);
        VM.etch(address(uint160(ALWAYS_ONE)), RETURN_ONE);
        VM.etch(copy, _patched(0x0f, ALWAYS_ONE));
        bytes32[] memory bad = inputs;
        bad[0] = bytes32(uint256(bad[0]) ^ 1);
        // a stand-in pairing that always answers 1 accepts the wrong input, so the real pairing is what rejects it
        require(IProofVerifier(copy).verify(proof, bad), "stand-in pairing should accept");
        require(!verifier.verify(proof, bad), "real pairing accepted the forgery");
    }

    /// Each return-data length check is load-bearing. With the pairing answered by a stand-in that returns 1, the
    /// honest proof verifies (control); the same copy then rejects when G1MSM or G1ADD returns no data, and a pairing
    /// stand-in that returns 1 in 64 bytes instead of 32 is rejected.
    function test_return_data_length_checked_for_each_precompile() public {
        VM.etch(address(uint160(ALWAYS_ONE)), RETURN_ONE);
        VM.etch(address(uint160(LONG_ONE)), RETURN_ONE_IN_64_BYTES);
        bytes memory oneAnswer = _patched(0x0f, ALWAYS_ONE);
        address control = address(0xC0DE20);
        VM.etch(control, oneAnswer);
        require(IProofVerifier(control).verify(proof, inputs), "control: stand-in pairing should accept");
        address longPairing = address(0xC0DE21);
        VM.etch(longPairing, _patched(0x0f, LONG_ONE));
        require(!IProofVerifier(longPairing).verify(proof, inputs), "64-byte pairing answer accepted");
        if (inputs.length == 0) return;
        uint8[2] memory pcs = [uint8(0x0b), uint8(0x0c)];
        for (uint256 k = 0; k < 2; ++k) {
            address copy = address(uint160(0xC0DE22 + k));
            VM.etch(copy, _redirect(_patched(0x0f, ALWAYS_ONE), pcs[k], EMPTY));
            require(!IProofVerifier(copy).verify(proof, inputs), "precompile with no return data accepted");
        }
    }

    /// Gas of one honest verify call, read from `forge test --gas-report` for this test alone.
    function test_gas_honest() public view {
        require(verifier.verify(proof, inputs), "honest proof rejected");
    }
}
