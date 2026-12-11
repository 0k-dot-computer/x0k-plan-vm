-- spec-oracle: the PLAN specification's own reference interpreter,
-- `spec/Plan.hs` of github.com/xocore-tech/plan, behind the differential
-- harness's oracle protocol. `differ` runs it as the tie-breaker, on the
-- vectors where reaver and plan-vm disagree (`--spec-oracle` runs it on all).
--
-- `Plan.hs` is upstream's, unmodified, compiled from the pinned plan bundle
-- (flake.nix, `planSpecSrcRev`). It is 43 lines: the four-constructor `Val`,
-- `arity`, the application operator `%` (evaluate the head, execute when
-- saturated, argument lazy), the law-body reader `kal`/`judge`, and `op`, the
-- primitives. This file adds the codecs and one input reading, and reduces
-- nothing itself.
--
-- What Plan.hs does not evaluate, and what this file answers instead:
--
-- * Its primitives are `op 0 x = <x>`, `op 1 (0 a m b) = {a+1 m b}` and
--   `op 2 (0 p l a z m o)` = the eliminator: the pin's own nat picks the
--   primitive. `SPEC.txt`, from the same commit, has ONE dispatcher, `<0>`,
--   with the primitive as the argument's head: `S0(0 i)`, `S0(1 a m b)`,
--   `S0(2 p l a z m o)` (D-001). The vectors are in SPEC.txt's form. A call
--   written out in the input as `(<0> (k …))`, with k and the argument count
--   one of S0's rows, is handed to `op k` in Plan.hs's form; the two rules
--   are the same rule. Any other `<0>`, `<1>` or `<2>` in the input, and a
--   `<0>`, `<1>` or `<2>` the evaluation would construct, is where the two
--   readings part, so the vector is "not run".
-- * It has no op 3 or above: no BPLAN (`<66>`, the named primitives, `Fixed`
--   among them) and no RPLAN (`<82>`). Those are outside the spec. A pin of
--   such a nat is plain data until it is applied; an evaluation that applies
--   one is "not run".
-- * No codec, no seeds, no jets, no effects: value vectors only.
-- * It is lazy Haskell, and the only way to read a value back is to demand
--   all of it, as reaver's is. It answers deep normal forms, never `E`'s
--   weak head normal form with its redexes left in place.
--
-- A "not run" answer is `{"ok":false,"error":"not run: …"}`; `differ` shows it
-- as not run, never as a refusal. Every other `ok:false` is Plan.hs failing to
-- reach a normal form: an unmatched pattern (the spec's divergence), a cyclic
-- value, a limit, or the per-case timeout (SPEC_ORACLE_TIMEOUT seconds,
-- default 10).
--
-- Ops: {"op":"eval_dump","value":<full dump>} -> {"ok":true,"value":<full dump>}
--      {"op":"substrate_info"}                -> {"ok":true,"backend":"spec-plan","rev":…}
--      {"op":"shutdown"}                      -> {"ok":true,"status":"bye"}

{-# LANGUAGE LambdaCase, ScopedTypeVariables #-}

module Main (main) where

import Control.Exception
import qualified Data.IntMap.Lazy as IM
import Data.IORef
import Data.List (isInfixOf)
import qualified Data.Set as S
import Numeric (readHex, showHex)
import Numeric.Natural (Natural)
import System.Environment (lookupEnv)
import System.IO
import System.Mem.StableName
import System.Timeout (Timeout, timeout)

import OracleJson
import Plan (Val (..), op, (%))

-- The plan revision Plan.hs was taken from; the flake substitutes the pin.
planRev :: String
planRev = "@PLAN_REV@"

newtype NotRun = NotRun String deriving Show
instance Exception NotRun

-- ── Full dump in ───────────────────────────────────────────────────────────

-- The dump parsed to a table first, because what a node means depends on its
-- context: the `<0>` heading an S0 call is Plan.hs's `op k`, any other is not.
data Node = NNat Natural | NApp Int Int | NPin Int | NLaw Natural Int Int

type Table = IM.IntMap Node

-- next index, the dump's ids to indices, the nodes
type St = (Int, IM.IntMap Int, Table)

hexNat :: String -> Either String Natural
hexNat h = case readHex h of
    [(n, "")] -> Right n
    _         -> Left ("bad hex nat " <> show h)

parse :: J -> Either String (Int, Table)
parse j0 = (\(r, (_, _, t)) -> (r, t)) <$> go (0, IM.empty, IM.empty) j0
  where
    go st = \case
        JArr [JStr "n", JStr h] -> (\n -> add (NNat n) st) <$> hexNat h
        JArr [JStr "r", JNum i] -> let (_, defs, _) = st in case IM.lookup (fromInteger i) defs of
            Just ix -> Right (ix, st)
            Nothing -> Left ("undefined node " <> show i)
        JArr [JStr "a", f, x]                  -> app st f x
        JArr [JStr "p", v]                     -> pin st v
        JArr [JStr "l", JStr a, m, b]          -> law st a m b
        JArr [JStr "a!", JNum i, f, x]         -> def i <$> app st f x
        JArr [JStr "p!", JNum i, v]            -> def i <$> pin st v
        JArr [JStr "l!", JNum i, JStr a, m, b] -> def i <$> law st a m b
        other -> Left ("bad full-dump node: " <> showJ other "")
    add n (next, defs, tab) = (next, (next + 1, defs, IM.insert next n tab))
    def i (ix, (next, defs, tab)) = (ix, (next, IM.insert (fromInteger i) ix defs, tab))
    app st f x = do
        (fi, s1) <- go st f
        (xi, s2) <- go s1 x
        Right (add (NApp fi xi) s2)
    pin st v = do
        (vi, s1) <- go st v
        Right (add (NPin vi) s1)
    law st a m b = do
        n <- hexNat a
        (mi, s1) <- go st m
        (bi, s2) <- go s1 b
        Right (add (NLaw n mi bi) s2)

-- `<k>` for k ≤ 2: the pins whose meaning Plan.hs and SPEC.txt read apart.
opcodePin :: Table -> Int -> Maybe Natural
opcodePin t i = case t IM.! i of
    NPin j | NNat k <- t IM.! j, k <= 2 -> Just k
    _ -> Nothing

-- `(<0> (k a1 … an))` written out, with (k, n) one of S0's rows.
s0Call :: Table -> Int -> Maybe (Natural, [Int])
s0Call t i = case t IM.! i of
    NApp f x
        | opcodePin t f == Just 0
        , Just (k, args) <- spine x []
        , k <= 2
        , length args == [1, 3, 6] !! fromIntegral k
        -> Just (k, args)
    _ -> Nothing
  where
    spine j acc = case t IM.! j of
        NApp g y -> spine g (y : acc)
        NNat k   -> Just (k, acc)
        _        -> Nothing

-- The opcode pins the input holds anywhere but at the head of an S0 call.
strays :: Table -> Int -> S.Set Natural
strays t = (memo IM.!)
  where
    memo = IM.mapWithKey at t
    at i n = case s0Call t i of
        Just (_, args) -> S.unions (map (memo IM.!) args)
        Nothing -> case n of
            NNat _     -> S.empty
            NPin j     -> maybe (memo IM.! j) S.singleton (opcodePin t i)
            NApp f x   -> (memo IM.! f) <> (memo IM.! x)
            NLaw _ m b -> (memo IM.! m) <> (memo IM.! b)

-- Every node as a Plan.hs value, sharing kept: one lazy value per node.
build :: Table -> IM.IntMap Val
build t = vals
  where
    vals = IM.mapWithKey at t
    v = (vals IM.!)
    at i n = case s0Call t i of
        Just (0, [x])                -> pinOp (v x)
        Just (1, [a, m, b])          -> op 1 (N 0 % v a % v m % v b)
        Just (2, [p, l, a, z, m, o]) -> op 2 (N 0 % v p % v l % v a % v z % v m % v o)
        _ -> case n of
            NNat k     -> N k
            NPin j     -> P (v j)
            NLaw a m b -> L a (v m) (v b)
            NApp f x   -> v f % v x
    -- S0(0 i) = Ei; <i>. Pinning 0, 1 or 2 makes an opcode pin.
    pinOp x = case x of
        N k | k <= 2 -> throw (NotRun ("the evaluation constructs <" <> show k
                                       <> ">, which Plan.hs and SPEC.txt read differently"))
        _ -> op 0 x

-- ── Full dump out ──────────────────────────────────────────────────────────

-- Demands the value node by node, naming each by heap identity so sharing
-- survives. A node met again while its own children are being dumped is a
-- cycle (a self-referential let), which has no finite normal form.
dump :: Val -> IO J
dump root = do
    memo <- newIORef (IM.empty :: IM.IntMap [(StableName Val, (Integer, Bool))])
    next <- newIORef (0 :: Integer)
    let mark sn st = modifyIORef' memo (IM.adjust (map (\e@(s, (i, _)) -> if s == sn then (s, (i, st)) else e))
                                                  (hashStableName sn))
        go v0 = evaluate v0 >>= \v -> case v of
            N n -> pure (JArr [JStr "n", JStr (showHex n "")])
            _ -> do
                sn <- makeStableName v
                seen <- readIORef memo
                case lookup sn (IM.findWithDefault [] (hashStableName sn) seen) of
                    Just (i, True)  -> pure (JArr [JStr "r", JNum i])
                    Just (_, False) -> throwIO (ErrorCall "the value is cyclic: no finite normal form")
                    Nothing -> do
                        i <- readIORef next
                        writeIORef next (i + 1)
                        modifyIORef' memo (IM.insertWith (<>) (hashStableName sn) [(sn, (i, False))])
                        j <- case v of
                            P x     -> (\x' -> JArr [JStr "p!", JNum i, x']) <$> go x
                            L a m b -> do
                                m' <- go m
                                b' <- go b
                                pure (JArr [JStr "l!", JNum i, JStr (showHex a ""), m', b'])
                            A f x   -> do
                                f' <- go f
                                x' <- go x
                                pure (JArr [JStr "a!", JNum i, f', x'])
                        mark sn True
                        pure j
    go root

-- ── The loop ───────────────────────────────────────────────────────────────

notRun :: String -> J
notRun why = JObj [("ok", JBool False), ("error", JStr ("not run: " <> why))]

refusal :: String -> J
refusal e = JObj [("ok", JBool False), ("error", JStr ("spec-Plan.hs: " <> take 200 e))]

-- Plan.hs's `op` has three clauses, and every opcode pin reaching it is one
-- this file handed it in the right shape, so a pattern failure in `op` is a
-- pin of a nat above 2 being applied.
classify :: S.Set Natural -> SomeException -> J
classify ops e
    | Just (NotRun why) <- fromException e = notRun why
    | Just (PatternMatchFail m) <- fromException e, "function op" `isInfixOf` m =
        notRun ("the evaluation applies a pin of a nat above 2 (the input holds "
                <> unwords [ "<" <> show o <> ">" | o <- S.toList ops ]
                <> "); Plan.hs has ops 0-2 only, and BPLAN and RPLAN are outside the spec")
    | otherwise = refusal (takeWhile (/= '\n') (displayException e))

-- Pins of nats above 2 anywhere in the input, for the not-run message.
highOps :: Table -> S.Set Natural
highOps t = S.fromList [ k | NPin j <- IM.elems t, NNat k <- [t IM.! j], k > 2 ]

evalDump :: Int -> J -> IO ()
evalDump micros node = case parse node of
    Left e -> reply (JObj [("ok", JBool False), ("error", JStr ("load: " <> e))])
    Right (root, t)
        | stray <- strays t root, not (S.null stray) -> reply (notRun
            ("the input holds " <> unwords [ "<" <> show k <> ">" | k <- S.toList stray ]
             <> " outside an S0 call; Plan.hs's pin nat names the primitive, where SPEC.txt dispatches on <0>'s argument"))
        | otherwise -> do
            let answer = (\j -> JObj [("ok", JBool True), ("value", j)]) <$> dump (build t IM.! root)
                -- the reply is rendered inside the timeout, so a divergent
                -- error message is caught too
                render j = let s = showJ j "" in evaluate (length s) >> pure s
                -- the timeout's own exception passes through to `timeout`;
                -- a stack or heap overflow is a refusal like any other
                passTimeout e k = case fromException e of
                    Just (_ :: Timeout) -> throwIO e
                    Nothing -> k
                settle e = passTimeout e (pure (classify (highOps t) e))
                unprintable e = passTimeout e (pure (showJ (refusal "failed, and its error could not be printed") ""))
            r <- timeout micros (((answer `catch` settle) >>= render) `catch` unprintable)
            case r of
                Nothing -> reply (refusal ("no normal form within " <> show (micros `div` 1000000) <> "s"))
                Just s  -> putStrLn s >> hFlush stdout

main :: IO ()
main = do
    hSetBuffering stdout LineBuffering
    secs <- maybe 10 read <$> lookupEnv "SPEC_ORACLE_TIMEOUT"
    loop (secs * 1000000)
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
                        reply (JObj [ ("ok", JBool True), ("backend", JStr "spec-plan")
                                    , ("rev", JStr planRev) ])
                        loop micros
                    Just (JStr "shutdown") -> reply (JObj [("ok", JBool True), ("status", JStr "bye")])
                    Just (JStr o) -> refuse ("spec-oracle: op " <> show o <> " is not served") >> loop micros
                    _ -> refuse "bad request: no op" >> loop micros
