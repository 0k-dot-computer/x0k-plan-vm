-- OracleJson: the JSON subset the differential harness's oracle protocol
-- speaks, shared by both oracle mains (`reaver/ReaverOracle.hs`,
-- `spec/SpecOracle.hs`). One request line in, one reply line out; the
-- protocol is `differ.rs`'s `LineProc`. Nothing here knows PLAN.

{-# LANGUAGE LambdaCase #-}

module OracleJson (J (..), parseJ, showJ, field, reply, refuse) where

import Data.Char (chr, isDigit, isSpace, ord)
import Numeric (readHex, showHex)
import System.IO (hFlush, stdout)

data J = JNull | JBool Bool | JNum Integer | JStr String | JArr [J] | JObj [(String, J)]

parseJ :: String -> Either String J
parseJ s = case value (skip s) of
    Right (j, rest) | all isSpace rest -> Right j
                    | otherwise        -> Left "trailing input"
    Left e -> Left e
  where
    skip = dropWhile isSpace
    value = \case
        '{' : r -> obj [] (skip r)
        '[' : r -> arr [] (skip r)
        '"' : r -> fmap (\(x, t) -> (JStr x, t)) (str "" r)
        'n':'u':'l':'l' : r -> Right (JNull, r)
        't':'r':'u':'e' : r -> Right (JBool True, r)
        'f':'a':'l':'s':'e' : r -> Right (JBool False, r)
        r@(c : _) | isDigit c || c == '-' ->
            let (sgn, r') = if c == '-' then (negate, drop 1 r) else (id, r)
                (ds, t)   = span isDigit r'
            in if null ds then Left "bad number" else Right (JNum (sgn (read ds)), t)
        _ -> Left "unexpected input"
    arr acc = \case
        ']' : r -> Right (JArr (reverse acc), r)
        r -> do
            (x, t) <- value (skip r)
            case skip t of
                ',' : t' -> arr (x : acc) (skip t')
                ']' : t' -> Right (JArr (reverse (x : acc)), t')
                _        -> Left "bad array"
    obj acc = \case
        '}' : r -> Right (JObj (reverse acc), r)
        '"' : r -> do
            (k, t) <- str "" r
            case skip t of
                ':' : t' -> do
                    (x, t'') <- value (skip t')
                    case skip t'' of
                        ',' : u -> obj ((k, x) : acc) (skip u)
                        '}' : u -> Right (JObj (reverse ((k, x) : acc)), u)
                        _       -> Left "bad object"
                _ -> Left "bad object key"
        _ -> Left "bad object"
    str acc = \case
        '"' : r -> Right (reverse acc, r)
        '\\' : c : r -> case c of
            'n' -> str ('\n' : acc) r
            't' -> str ('\t' : acc) r
            'r' -> str ('\r' : acc) r
            'b' -> str ('\b' : acc) r
            'f' -> str ('\f' : acc) r
            'u' | (h, r') <- splitAt 4 r, [(n, "")] <- readHex h -> str (chr n : acc) r'
            _   -> str (c : acc) r
        c : r -> str (c : acc) r
        [] -> Left "unterminated string"

showJ :: J -> ShowS
showJ = \case
    JNull     -> showString "null"
    JBool b   -> showString (if b then "true" else "false")
    JNum n    -> shows n
    JStr s    -> showChar '"' . foldr (\c k -> esc c . k) id s . showChar '"'
    JArr xs   -> showChar '[' . commas (map showJ xs) . showChar ']'
    JObj kvs  -> showChar '{' . commas [showJ (JStr k) . showChar ':' . showJ v | (k, v) <- kvs]
                 . showChar '}'
  where
    commas [] = id
    commas (x : xs) = x . foldr (\y k -> showChar ',' . y . k) id xs
    esc '"'  = showString "\\\""
    esc '\\' = showString "\\\\"
    esc c | ord c < 0x20 = showString "\\u" . showString (pad (showHex (ord c) ""))
          | otherwise    = showChar c
    pad h = replicate (4 - length h) '0' <> h

field :: String -> J -> Maybe J
field k (JObj kvs) = lookup k kvs
field _ _          = Nothing

reply :: J -> IO ()
reply j = putStrLn (showJ j "") >> hFlush stdout

refuse :: String -> IO ()
refuse e = reply (JObj [("ok", JBool False), ("error", JStr e)])
