use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("lgpd_incidents", |table| {
            table.id();
            table.string("title");
            table.text("description").nullable();
            table.timestamp("occurred_at").nullable();
            // When the controller learned the incident affected personal data: the deadline starts here.
            table.timestamp("discovered_at");
            table.timestamp("due_at").index();
            // Null while under assessment.
            table.string("risk").length(20).nullable();
            table.json("data_categories").nullable();
            table.big_integer("affected_subjects").nullable();
            table.text("measures").nullable();
            table.timestamp("anpd_notified_at").nullable();
            table.string("anpd_protocol").nullable();
            table.timestamp("subjects_notified_at").nullable();
            table.timestamp("closed_at").nullable();
            // Set when the ANPD notice was partial (Res. CD/ANPD 15/2024, art. 6, § 3).
            table.timestamp("complement_due_at").nullable().index();
            table.timestamp("complemented_at").nullable();
            table.timestamp("created_at");
            table.timestamp("updated_at");
        })
        .await
}
