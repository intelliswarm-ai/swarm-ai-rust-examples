use schemars::JsonSchema;
use serde::Deserialize;
use swarm_ai::{llm::ModelAgent, run_sequential, Task};
use swarm_ai_rust_examples::ollama;

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct Invoice {
    vendor: String,
    total: f64,
    currency: String,
    due_date: String,
}
#[derive(Deserialize, JsonSchema)]
struct Address {
    street: String,
    city: String,
    country: String,
}
#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct Customer {
    name: String,
    email: String,
    billing_address: Address,
}
#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct LineItem {
    description: String,
    quantity: u32,
    unit_price: f64,
}
#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct Order {
    order_id: String,
    items: Vec<LineItem>,
    total: f64,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (client, model) = ollama()?;
    let agent = ModelAgent::new(
        &client,
        &model,
        "Extract the requested fields from the current document.",
    );
    let invoice = Task {
        id: "invoice",
        description:
            "Invoice #4521 from Acme Cloud Services. Amount: 1,249.00 USD. Due: 2026-05-15.",
        agent: &agent,
        depends_on: &[],
    }
    .with_output_type::<Invoice>();
    let customer=Task{id:"customer",description:"Customer: Jane Smith <jane@acme.test>. Billing address: 221B Baker Street, London, UK.",agent:&agent,depends_on:&[]}.with_output_type::<Customer>();
    let order=Task{id:"order",description:"Order ORD-9912. Widget A x3 @ $4.50, Widget B x1 @ $12.00, Shipping x1 @ $7.95. Total $33.45.",agent:&agent,depends_on:&[]}.with_output_type::<Order>();
    let run = run_sequential(
        "extract",
        &[invoice.as_task(), customer.as_task(), order.as_task()],
        &Default::default(),
    )?;
    let bill = invoice.read(&run.task_outputs[0])?;
    let person = customer.read(&run.task_outputs[1])?;
    let receipt = order.read(&run.task_outputs[2])?;
    println!(
        "Invoice: {} {:.2} {}, due {}",
        bill.vendor, bill.total, bill.currency, bill.due_date
    );
    println!(
        "Customer: {} <{}>, {}, {}, {}",
        person.name,
        person.email,
        person.billing_address.street,
        person.billing_address.city,
        person.billing_address.country
    );
    println!(
        "Order {}: {} items, total {:.2}",
        receipt.order_id,
        receipt.items.len(),
        receipt.total
    );
    for item in receipt.items {
        println!(
            "{} x{} @ {:.2}",
            item.description, item.quantity, item.unit_price
        );
    }
    Ok(())
}
