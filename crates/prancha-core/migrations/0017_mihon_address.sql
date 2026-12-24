-- As obras do Mihon passam a sincronizar, pelo endereço delas na fonte (extensions/address.rs). O próximo envio repassa
-- a biblioteca inteira, para levar as que já estavam neste aparelho. A troca do número antigo do PC pelo endereço
-- precisa do banco do Suwayomi, então acontece com o app aberto (extensions/identity.rs).
UPDATE sync_state SET full_push = 1;
