-- reaver-oracle: reaver's own evaluator behind the differential harness's
-- one-JSON-line-in/out oracle protocol (`differ --oracle reaver`).
--
-- The evaluator is upstream's, unmodified: `Types`, `Print` and `Plan` are
-- compiled from the pinned reaver bundle (flake.nix, `reaverSrcRev`), and
-- this file adds only the two codecs the protocol needs: full-dump JSON in,
-- full-dump JSON out. The JSON itself is `../OracleJson.hs`, shared with the
-- spec interpreter's main. Nothing here reduces anything. A value is built by
-- folding reaver's own `%` over the dump, which is reaver's reading of the
-- spec's `E` (evaluate the head, execute when saturated, arguments lazy), and
-- the normal form is `Control.DeepSeq.force` over the result, which is what
-- reaver's own REPL does before it prints.
--
-- Ops (all the protocol differ.rs speaks; reaver has no compiler lane):
--   {"op":"eval_dump","value":<full dump>} -> {"ok":true,"value":<full dump>}
--   {"op":"substrate_info"}                -> {"ok":true,"backend":"reaver","rev":…}
--   {"op":"shutdown"}                      -> {"ok":true,"status":"bye"}
-- Anything else, and every evaluation failure, answers {"ok":false,"error":s}.
--
-- One limit is reaver's representation, not this file's: a reaver `Val` is
-- always evaluated as far as it has been demanded, and the only way to read
-- one back is to demand all of it. A normal form that holds an unreduced
-- redex (a stuck application's argument, a pin's interior) therefore comes
-- back reduced, or refused if reducing it fails, or never if it diverges
-- (the per-case timeout, REAVER_ORACLE_TIMEOUT seconds, default 10). The
-- harness meets this by deep-normalizing the Rust side before comparing
-- (`deep_nf` in differ.rs); against the frozen records, which hold the
-- spec's `E`, v24, v25 and v27 disagree by construction (D-003, D-007).

{-# LANGUAGE ImplicitParams, LambdaCase, ScopedTypeVariables #-}

module Main (main) where

import Control.DeepSeq (force)
import Control.Exception
import qualified Data.IntMap.Strict as IM
import Data.IORef
import qualified Data.Vector as V
import Numeric (readHex, showHex)
import Numeric.Natural (Natural)
import System.Environment (lookupEnv)
import System.IO
import System.Mem.StableName
import System.Timeout (timeout)

import OracleJson
import Plan (InActor, withNewRts, (%), mkPin)
import Types

-- The reaver revision this binary was built from. The flake substitutes the
-- pin (`reaverSrcRev`) at build time; the placeholder surviving means someone
-- built this by hand, and `substrate_info` says so rather than guessing.
reaverRev :: String
reaverRev = "@REAVER_REV@"

-- ── Full dump in: build with reaver's own `%` ──────────────────────────────

hexNat :: String -> Either String Natural
hexNat h = case readHex h of
    [(n, "")] -> Right n
    _         -> Left ("bad hex nat " <> show h)

-- The dump defines each DAG id at its first occurrence, left to right, so a
-- single pass threading the definitions is enough.
load :: InActor => J -> Either String Val
load j0 = fst <$> go IM.empty j0
  where
    go defs = \case
        JArr [JStr "n", JStr h] -> (\n -> (N n, defs)) <$> hexNat h
        JArr [JStr "r", JNum i] -> case IM.lookup (fromIntegral i) defs of
            Just v  -> Right (v, defs)
            Nothing -> Left ("undefined node " <> show i)
        JArr [JStr "a", f, x]              -> app defs f x
        JArr [JStr "p", v]                 -> pin defs v
        JArr [JStr "l", JStr a, m, b]      -> law defs a m b
        JArr [JStr "a!", JNum i, f, x]     -> def i <$> app defs f x
        JArr [JStr "p!", JNum i, v]        -> def i <$> pin defs v
        JArr [JStr "l!", JNum i, JStr a, m, b] -> def i <$> law defs a m b
        other -> Left ("bad full-dump node: " <> showJ other "")
    def i (v, defs) = (v, IM.insert (fromIntegral i) v defs)
    app defs f x = do
        (fv, d1) <- go defs f
        (xv, d2) <- go d1 x
        Right (fv % xv, d2)
    pin defs v = do
        (iv, d1) <- go defs v
        Right (mkPin iv, d1)
    law defs a m b = do
        n <- hexNat a
        (mv, d1) <- go defs m
        (bv, d2) <- go d1 b
        Right (L n mv bv, d2)

-- ── Full dump out, sharing kept by heap identity ───────────────────────────

-- A reaver App is one node holding its whole spine; the dump's App is binary.
-- The spine's outermost binary node carries the id, the inner ones are plain.
dump :: Val -> IO J
dump root = do
    memo <- newIORef (IM.empty :: IM.IntMap [(StableName Val, Integer)])
    next <- newIORef (0 :: Integer)
    let go v = case v of
            N n -> pure (JArr [JStr "n", JStr (showHex n "")])
            _ -> do
                sn <- makeStableName v
                seen <- readIORef memo
                case lookup sn (IM.findWithDefault [] (hashStableName sn) seen) of
                    Just i  -> pure (JArr [JStr "r", JNum i])
                    Nothing -> do
                        i <- readIORef next
                        writeIORef next (i + 1)
                        modifyIORef' memo (IM.insertWith (<>) (hashStableName sn) [(sn, i)])
                        case v of
                            P _ _ x   -> (\x' -> JArr [JStr "p!", JNum i, x']) <$> go x
                            L a m b   -> do
                                m' <- go m
                                b' <- go b
                                pure (JArr [JStr "l!", JNum i, JStr (showHex a ""), m', b'])
                            A f xs | V.null xs -> go f
                            A f xs    -> do
                                f'  <- go f
                                xs' <- mapM go (V.toList xs)
                                let spine = foldl (\acc x -> JArr [JStr "a", acc, x]) f' (init xs')
                                pure (JArr [JStr "a!", JNum i, spine, last xs'])
    go root

-- ── The loop ───────────────────────────────────────────────────────────────

evalDump :: InActor => Int -> J -> IO ()
evalDump micros node = case load node of
    Left e  -> refuse ("load: " <> e)
    Right v -> do
        r <- timeout micros (try (evaluate (force v) >>= dump >>= evaluate . force'))
        case r of
            Nothing -> refuse ("reaver: no normal form within " <> show (micros `div` 1000000) <> "s")
            Just (Left (e :: SomeException)) -> refuse ("reaver: " <> takeWhile (/= '\n') (displayException e))
            Just (Right j) -> reply (JObj [("ok", JBool True), ("value", j)])
  where
    -- the reply is rendered inside the timeout so a divergent print is caught too
    force' j = length (showJ j "") `seq` j

main :: IO ()
main = do
    hSetBuffering stdout LineBuffering
    secs <- maybe 10 read <$> lookupEnv "REAVER_ORACLE_TIMEOUT"
    withNewRts (loop (secs * 1000000))
  where
    loop micros = do
        eof <- isEOF
        if eof then pure () else do
            line <- getLine
            case parseJ line of
                Left e -> refuse ("bad request: " <> e) >> loop micros
                Right req -> case field "op" req of
                    Just (JStr "eval_dump") -> case field "value" req of
                        Just v  -> evalDump micros v >> loop micros
                        Nothing -> refuse "eval_dump: missing value" >> loop micros
                    Just (JStr "substrate_info") -> do
                        reply (JObj [ ("ok", JBool True), ("backend", JStr "reaver")
                                    , ("rev", JStr reaverRev) ])
                        loop micros
                    Just (JStr "shutdown") -> reply (JObj [("ok", JBool True), ("status", JStr "bye")])
                    Just (JStr op) -> refuse ("reaver-oracle: op " <> show op <> " is not served") >> loop micros
                    _ -> refuse "bad request: no op" >> loop micros
