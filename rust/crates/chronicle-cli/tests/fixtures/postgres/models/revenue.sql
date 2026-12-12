-- Paid revenue per customer, from orders.
CREATE OR REPLACE VIEW revenue AS
SELECT
    customer_id,
    sum(amount)::numeric(12, 2) AS total,
    count(*)::int AS order_count
FROM orders
WHERE status = 'paid'
GROUP BY customer_id;
