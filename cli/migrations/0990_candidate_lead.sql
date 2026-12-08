-- ECB holds (#203 follow-up). A statement's first sentence, kept where its title says nothing about the decision
-- (the ECB's "Monetary policy decisions"). Fixer reads it only as a hold signal (ADR 0018), never copies it into a
-- page. Null for every other source and for candidates stored before this column.

alter table candidates add column if not exists lead text;
