-- Add Paramount+ to all_providers and user_subscriptions
INSERT OR IGNORE INTO all_providers (id, name, provider_type, icon_slug) VALUES
    ('paramount_plus', 'Paramount+', 'subscription', 'paramount_plus');

INSERT OR IGNORE INTO user_subscriptions (provider_id, is_enabled) VALUES
    ('paramount_plus', 1);
