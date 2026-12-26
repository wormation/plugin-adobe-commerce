use super::*;

impl<T: Transport> Runner<'_, '_, T> {
    pub(super) fn statuses(&mut self, p: &Params) -> Result<Vec<Value>> {
        let mode = p.output_mode()?;
        match p.operation.value {
            "orderState.list" => Ok(emit(
                json!([
                    "new",
                    "pending_payment",
                    "processing",
                    "complete",
                    "closed",
                    "canceled",
                    "holded",
                    "payment_review"
                ]),
                mode,
                "state",
            )),
            "order.statusHistory" => {
                let id = p.required("id", "Order ID")?;
                let since = p.text("since")?;
                let path = format!("V1/orders/{}/comments", encode_component(&id));
                let mut history = items_of(self.client.get(&path, &[])?);
                history.retain(|entry| {
                    entry["status"].as_str().is_some_and(|s| !s.is_empty())
                        && since.as_ref().is_none_or(|date| {
                            entry["created_at"]
                                .as_str()
                                .is_some_and(|s| s >= date.as_str())
                        })
                });
                for entry in &mut history {
                    entry["order_id"] = id_value(&id)
                }
                Ok(emit(Value::Array(history), mode, "value"))
            }
            _ => {
                // Core Sales exposes no status dictionary. Only ask for the two
                // fields needed for distinct observed (state, status) pairs.
                let mut config = p.config.clone();
                config.insert("outputMode".into(), json!("split"));
                let scan = Params::new(&config, p.scope.item, p.scope.index, p.operation);
                let orders = self.search(
                    "V1/orders",
                    &scan,
                    p.criteria()?,
                    &[("fields".into(), "items[state,status],total_count".into())],
                )?;
                let pairs = orders
                    .iter()
                    .filter_map(|row| Some((row["state"].as_str()?, row["status"].as_str()?)))
                    .collect::<std::collections::BTreeSet<_>>();
                let rows = pairs
                    .into_iter()
                    .map(|(state, status)| json!({"state":state,"status":status}))
                    .collect();
                Ok(emit(Value::Array(rows), mode, "value"))
            }
        }
    }

    /// Resolve explicitly requested increment IDs before dispatch. Never try a
    /// write against a numeric order number to find out whether it was an ID.
    pub(super) fn run_document(
        &mut self,
        p: &Params,
        items: &[Value],
        collection: &str,
    ) -> Result<Vec<Value>> {
        let kind = p.select("idType", &["standard", "entity", "increment"], "standard")?;
        if kind == "standard" {
            if (p.active("confirm")
                || matches!(
                    p.operation.value,
                    "invoice.create" | "order.setStatus" | "order.updateAddress"
                ))
                && let Some(id) = p.text("id")?
                && (id.starts_with('0') || id.parse::<u64>().is_err())
            {
                return Err(Error::Config(
                    "Use a positive entity ID or select Increment ID".into(),
                ));
            }
            return self.dispatch(p, items);
        }
        let id = p.required("id", "ID")?;
        let entity = if kind == "increment" {
            let mut criteria = Criteria::default();
            criteria.add_filter("increment_id", &id, "eq");
            criteria.page_size = Some(2);
            let page = self
                .client
                .get(&format!("V1/{collection}"), &criteria.to_params())?;
            let rows = page["items"]
                .as_array()
                .ok_or_else(|| Error::Execution("Expected a document search result".into()))?;
            if rows.len() != 1
                || page["total_count"].as_u64().is_some_and(|n| n != 1)
                || !id_matches(&rows[0]["increment_id"], &id)
            {
                return Err(Error::Execution(format!(
                    "Expected one exact {collection} match for '{id}'"
                )));
            }
            let value = &rows[0]["entity_id"];
            value
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| value.to_string())
        } else {
            id
        };
        if !matches!(entity.parse::<u64>(), Ok(1..)) {
            return Err(Error::Config("Expected a positive entity ID".into()));
        }
        let mut config = p.config.clone();
        config.insert("id".into(), json!(entity));
        let resolved = Params::new(&config, p.scope.item, p.scope.index, p.operation);
        match p.operation.value {
            "order.get" => self.get_by_id("V1/orders", &resolved),
            "shipment.get" => self.get_by_id("V1/shipment", &resolved),
            _ => self.dispatch(&resolved, items),
        }
    }

    pub(super) fn sales_list(&mut self, p: &Params, path: &str) -> Result<Vec<Value>> {
        let mut criteria = p.criteria()?;
        if let Some(id) = p.text("orderId")? {
            criteria.add_filter("order_id", &id, "eq")
        }
        if let Some(date) = p.text("since")? {
            criteria.add_filter("updated_at", &date, "gteq")
        }
        self.search(&format!("V1/{path}"), p, criteria, &[])
    }

    pub(super) fn sales(&mut self, p: &Params) -> Result<Vec<Value>> {
        let op = p.operation.value;
        let result = match op {
            "orderItem.list" => return self.sales_list(p, "orders/items"),
            "invoice.list" => return self.sales_list(p, "invoices"),
            "creditMemo.list" => return self.sales_list(p, "creditmemos"),
            "transaction.list" => return self.sales_list(p, "transactions"),
            "orderItem.get" => return self.get_by_id("V1/orders/items", p),
            "invoice.get" => return self.get_by_id("V1/invoices", p),
            "creditMemo.get" => return self.get_by_id("V1/creditmemo", p),
            "transaction.get" => return self.get_by_id("V1/transactions", p),
            "shipment.deleteTrack" => return self.delete("V1/shipment/track", p),
            "order.create" | "order.save" | "invoice.save" | "creditMemo.save"
            | "shipment.save" => {
                let body = json!({"entity":p.json_object("data","Entity")?});
                match op {
                    "order.create" => self.client.put("V1/orders/create", &body)?,
                    "order.save" => self.client.post("V1/orders", &body)?,
                    "invoice.save" => self.client.post("V1/invoices/", &body)?,
                    "creditMemo.save" => self.client.post("V1/creditmemo", &body)?,
                    _ => self.client.post("V1/shipment/", &body)?,
                }
            }
            "order.updateAddress" => {
                let id = p.required("id", "Order ID")?;
                let mut entity = p.json_object("data", "Address")?;
                entity.insert("parent_id".into(), id_value(&id));
                self.client.put(
                    &format!("V1/orders/{}", encode_component(&id)),
                    &json!({"entity":entity}),
                )?
            }
            "creditMemo.refund" => self.client.post(
                "V1/creditmemo/refund",
                &json!({
                    "creditmemo":p.json_object("data","Credit memo")?,
                    "offlineRequested":!p.flag("online")?
                }),
            )?,
            "invoice.create" | "invoice.refund" | "order.refund" => return self.create_document(p),
            _ => {
                let id = p.required("id", "ID")?;
                let (base, key) = match op.split_once('.').map(|s| s.0) {
                    Some("order") => ("orders", "orderId"),
                    Some("invoice") => ("invoices", "invoiceId"),
                    Some("creditMemo") => ("creditmemo", "creditMemoId"),
                    Some("shipment") => ("shipment", "shipmentId"),
                    _ => return Err(Error::Config(format!("Unsupported operation {op}"))),
                };
                let path = format!("V1/{base}/{}", encode_component(&id));
                let response = match op {
                    "order.getStatus" => {
                        return Ok(vec![
                            json!({"orderId":id_value(&id),"status":self.client.get(&format!("{path}/statuses"),&[])?}),
                        ]);
                    }
                    "order.comments"
                    | "invoice.comments"
                    | "creditMemo.comments"
                    | "shipment.comments" => {
                        return Ok(emit(
                            self.client.get(&format!("{path}/comments"), &[])?,
                            p.output_mode()?,
                            "value",
                        ));
                    }
                    "invoice.addComment" | "creditMemo.addComment" => {
                        let endpoint = if op == "invoice.addComment" {
                            "V1/invoices/comments".into()
                        } else {
                            format!("{path}/comments")
                        };
                        self.client.post(&endpoint,&json!({"entity":{
                            "parent_id":id_value(&id),"comment":p.required("comment","Comment")?,
                            "is_customer_notified":u8::from(p.flag("notify")?),
                            "is_visible_on_front":u8::from(p.flag("visibleOnFront")?)
                        }}))?
                    }
                    "order.sendEmail" | "invoice.sendEmail" | "creditMemo.sendEmail" => {
                        self.client.post(&format!("{path}/emails"), &json!({}))?
                    }
                    "invoice.capture" => {
                        self.client.post(&format!("{path}/capture"), &json!({}))?
                    }
                    _ => return Err(Error::Config(format!("Unsupported operation {op}"))),
                };
                return Ok(action(key, &id, response));
            }
        };
        Ok(emit(result, OutputMode::Raw, "result"))
    }

    fn create_document(&mut self, p: &Params) -> Result<Vec<Value>> {
        let id = p.required("id", "ID")?;
        let mut body = json!({"notify":p.flag("notify")?,"appendComment":p.flag("appendComment")?});
        if let Some(items) = p.json("items")? {
            if !items.as_array().is_some_and(|rows| {
                !rows.is_empty()
                    && rows.iter().all(|row| {
                        let id = &row["order_item_id"];
                        let qty = &row["qty"];
                        id.as_u64()
                            .or_else(|| id.as_str()?.parse().ok())
                            .is_some_and(|n| n > 0)
                            && qty
                                .as_f64()
                                .or_else(|| qty.as_str()?.parse().ok())
                                .is_some_and(|n| n.is_finite() && n > 0.0)
                    })
            }) {
                return Err(Error::Config(
                    "items must be a non-empty array with positive order_item_id and qty; leave blank for all".into(),
                ));
            }
            body["items"] = items;
        }
        if let Some(arguments) = p.json("arguments")? {
            if !arguments.is_object() {
                return Err(Error::Config("arguments must be a JSON object".into()));
            }
            body["arguments"] = arguments;
        }
        if let Some(comment) = p.text("comment")? {
            body["comment"] = json!({"comment":comment,"is_visible_on_front":u8::from(p.flag("visibleOnFront")?)});
        }
        let (source, verb, parent, created) = match p.operation.value {
            "invoice.create" => {
                body["capture"] = json!(p.flag("capture")?);
                ("order", "invoice", "orderId", "invoiceId")
            }
            "invoice.refund" => {
                body["isOnline"] = json!(p.flag("online")?);
                ("invoice", "refund", "invoiceId", "creditMemoId")
            }
            _ => ("order", "refund", "orderId", "creditMemoId"),
        };
        let result = self.client.post(
            &format!("V1/{source}/{}/{verb}", encode_component(&id)),
            &body,
        )?;
        Ok(vec![json!({parent:id_value(&id),created:result})])
    }
}
