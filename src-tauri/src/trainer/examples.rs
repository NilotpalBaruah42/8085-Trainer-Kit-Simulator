//! Ready-to-run 8085 assembly examples for the Trainer Kit editor.

use serde_json::{json, Value};

pub struct Example {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub code: &'static str,
}

pub fn examples() -> Vec<Example> {
    vec![
        Example {
            id: "addition8",
            name: "1. Add two 8-bit numbers",
            description: "Adds 2050H and 2051H and stores the sum at 2052H.",
            code: "; Add two 8-bit numbers: 2050H + 2051H -> 2052H
        ORG 2000H
        LXI H, 2050H
        MOV A, M
        INX H
        ADD M
        INX H
        MOV M, A
        HLT
        ORG 2050H
        DB 49H, 56H
",
        },
        Example {
            id: "subtract8",
            name: "2. Subtract two 8-bit numbers",
            description: "Computes 2050H - 2051H and stores the difference at 2052H.",
            code: "; Subtract two 8-bit numbers: 2050H - 2051H -> 2052H
        ORG 2000H
        LXI H, 2050H
        MOV A, M
        INX H
        SUB M
        INX H
        MOV M, A
        HLT
        ORG 2050H
        DB 84H, 37H
",
        },
        Example {
            id: "twos_complement",
            name: "3. 2's complement of a byte",
            description: "Reads the byte at 2050H and stores its 2's complement at 2051H.",
            code: "; 2's complement: 2050H -> 2051H
        ORG 2000H
        LDA 2050H
        CMA
        INR A
        STA 2051H
        HLT
        ORG 2050H
        DB 6AH
",
        },
        Example {
            id: "largest",
            name: "4. Largest number in an array",
            description: "Finds the largest of four bytes at 2061H-2064H and stores it at 2070H.",
            code: "; Largest element of an array (count at 2060H)
        ORG 2000H
        LXI H, 2060H
        MOV C, M
        INX H
        MOV A, M
        DCR C
LOOP:   INX H
        CMP M
        JNC SKIP
        MOV A, M
SKIP:   DCR C
        JNZ LOOP
        STA 2070H
        HLT
        ORG 2060H
        DB 04H, 12H, 7FH, 45H, 23H
",
        },
        Example {
            id: "sum_array",
            name: "5. Sum of an array",
            description: "Adds four bytes at 2061H-2064H and stores the 8-bit sum at 2070H.",
            code: "; Sum of an array: count at 2060H, elements from 2061H
        ORG 2000H
        LXI H, 2060H
        MOV C, M
        MVI A, 00H
        INX H
LOOP:   ADD M
        INX H
        DCR C
        JNZ LOOP
        STA 2070H
        HLT
        ORG 2060H
        DB 04H, 10H, 20H, 30H, 40H
",
        },
        Example {
            id: "multiply8",
            name: "6. Multiply two 8-bit numbers",
            description: "Multiplies 2050H by 2051H by repeated addition; stores the 16-bit product at 2070H-2071H.",
            code: "; Multiply two 8-bit numbers by repeated addition
        ORG 2000H
        LXI H, 0000H
        LXI D, 0000H
        LDA 2050H
        MOV E, A
        LDA 2051H
        MOV B, A
LOOP:   DAD D
        DCR B
        JNZ LOOP
        SHLD 2070H
        HLT
        ORG 2050H
        DB 07H, 09H
",
        },
    ]
}

pub fn examples_json() -> Value {
    let items: Vec<Value> = examples()
        .into_iter()
        .map(|e| {
            json!({
                "id": e.id,
                "name": e.name,
                "description": e.description,
                "code": e.code,
            })
        })
        .collect();
    json!({ "examples": items })
}
